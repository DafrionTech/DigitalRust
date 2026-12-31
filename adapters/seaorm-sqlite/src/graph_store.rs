//! A [`Store`] for any model, mapped from its descriptors onto SQLite tables (Aphrodites 1.8–1.11; spec §4).
//!
//! One table per concrete entity type, a column per value, a foreign-key column for each to-one
//! parent role (nullable when the role is optional), and a join table for every other relationship.
//! Foreign keys are checked at commit, so a request's rows are written in any order.
//! A deleted entity that can be brought back is one row of a table of its own, as JSON (ADR-035).
//! A request's staged events become rows of one outbox table, as CloudEvents JSON, in the same transaction (2.7).

use crate::{SqliteStore, StoreError};
use digitalrust_codecs::deleted;
use digitalrust_codecs::events::{from_cloudevent, to_cloudevent};
use digitalrust_core::concept::Value;
use digitalrust_core::entity::{EntityType, Model, Relationship, Side, ValueType};
use digitalrust_core::graph::{Deleted, Graph, Link};
use digitalrust_core::id::Id;
use digitalrust_runtime::events::Event;
use digitalrust_runtime::persistence::{Outbox, StorageFailure, Store, WorkError};
use sea_orm::{ConnectionTrait, DbBackend, DbErr, Statement, Value as Sql};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;

pub struct GraphStore {
    store: SqliteStore,
    model: &'static Model,
}

/// A row: its table and its columns' values after `id`, in [`GraphStore::columns`] order.
type Row = (String, Vec<Sql>);

impl GraphStore {
    pub fn new(store: SqliteStore, model: &'static Model) -> Self {
        Self { store, model }
    }

    /// The `CREATE TABLE` statements for the model.
    // shortcut: creates missing tables only, no versioned migrations; add them with the generator (spec §4).
    pub fn schema(&self) -> Vec<String> {
        let mut statements = Vec::new();
        for ty in self.concrete() {
            let mut columns = vec!["\"id\" TEXT PRIMARY KEY NOT NULL".to_owned()];
            for d in self.model.values(ty.name) {
                let sql_type = match d.ty {
                    ValueType::Text => "TEXT",
                    ValueType::Integer => "INTEGER",
                };
                columns.push(format!("{} {sql_type} NOT NULL", quote(&snake(d.name))));
            }
            for side in self.foreign_keys(ty) {
                let null = if side.far.min == 0 { "" } else { " NOT NULL" };
                columns.push(format!(
                    "{} TEXT{null}{}",
                    quote(&fk_column(&side)),
                    self.references(side.far.entity_type)
                ));
            }
            statements.push(create(&table(ty.name), &columns));
        }
        for rel in self.join_relationships() {
            let columns = [
                format!(
                    "\"parent_id\" TEXT NOT NULL{}",
                    self.references(rel.parent.entity_type)
                ),
                format!(
                    "\"child_id\" TEXT NOT NULL{}",
                    self.references(rel.child.entity_type)
                ),
                "PRIMARY KEY (\"parent_id\", \"child_id\")".to_owned(),
            ];
            statements.push(create(&join_table(rel), &columns));
        }
        statements.push(format!(
            "CREATE TABLE IF NOT EXISTS {OUTBOX} (\"seq\" INTEGER PRIMARY KEY AUTOINCREMENT, \
             \"source\" TEXT NOT NULL, \"id\" TEXT NOT NULL, \"envelope\" TEXT NOT NULL, \
             \"sent\" INTEGER NOT NULL DEFAULT 0, UNIQUE (\"source\", \"id\"))"
        ));
        statements.push(format!(
            "CREATE TABLE IF NOT EXISTS {DELETED} (\"id\" TEXT PRIMARY KEY NOT NULL, \
             \"at\" INTEGER NOT NULL, \"content\" TEXT NOT NULL)"
        ));
        statements
    }

    pub async fn bootstrap(&self) -> Result<(), StoreError> {
        let tx = self.store.begin().await?;
        for statement in self.schema() {
            tx.execute_unprepared(&statement)
                .await
                .map_err(StoreError)?;
        }
        tx.commit().await.map_err(StoreError)
    }

    fn concrete(&self) -> impl Iterator<Item = &'static EntityType> {
        self.model.types.iter().filter(|t| !t.is_abstract)
    }

    /// Roles held as a column of `ty`'s table: the child end of a relationship whose parent end allows one.
    fn foreign_keys(&self, ty: &EntityType) -> Vec<Side> {
        self.model
            .sides(ty.name)
            .filter(|s| !s.near_is_parent && s.far.max == Some(1))
            .collect()
    }

    fn join_relationships(&self) -> impl Iterator<Item = &'static Relationship> {
        self.model
            .relationships
            .iter()
            .filter(|r| r.parent.max != Some(1))
    }

    fn references(&self, ty: &str) -> String {
        match self.model.entity_type(ty) {
            Ok(t) if !t.is_abstract => format!(" REFERENCES {} (\"id\")", quote(&table(ty))),
            // shortcut: an abstract end has no single table to reference; the graph still checks it.
            _ => String::new(),
        }
    }

    /// Value columns, then foreign-key columns.
    fn columns(&self, ty: &EntityType) -> Vec<String> {
        let values = self.model.values(ty.name).map(|d| snake(d.name));
        let keys = self.foreign_keys(ty).into_iter().map(|s| fk_column(&s));
        values.chain(keys).collect()
    }

    async fn load(&self, tx: &impl ConnectionTrait) -> Result<Graph, DbErr> {
        let mut entities = Vec::new();
        let mut links = Vec::new();
        for ty in self.concrete() {
            let columns = self.columns(ty);
            let select = std::iter::once("\"id\"".to_owned())
                .chain(columns.iter().map(|c| quote(c)))
                .collect::<Vec<_>>()
                .join(", ");
            let sql = format!("SELECT {select} FROM {}", quote(&table(ty.name)));
            for row in tx.query_all(statement(sql, [])).await? {
                let id = Id::from_text(row.try_get::<String>("", "id")?);
                let mut values = BTreeMap::new();
                for d in self.model.values(ty.name) {
                    let column = snake(d.name);
                    let value = match d.ty {
                        ValueType::Text => Value::Text(row.try_get("", &column)?),
                        ValueType::Integer => Value::Int(row.try_get("", &column)?),
                    };
                    values.insert(d.name.to_owned(), value);
                }
                for side in self.foreign_keys(ty) {
                    if let Some(parent) = row.try_get::<Option<String>>("", &fk_column(&side))? {
                        links.push(Link {
                            relationship: side.relationship.name,
                            parent: Id::from_text(parent),
                            child: id.clone(),
                        });
                    }
                }
                let entity = self.model.restore(ty.name, id, values).map_err(|refusal| {
                    DbErr::Custom(format!("stored entity is invalid: {refusal}"))
                })?;
                entities.push(entity);
            }
        }
        for rel in self.join_relationships() {
            let sql = format!(
                "SELECT \"parent_id\", \"child_id\" FROM {}",
                quote(&join_table(rel))
            );
            for row in tx.query_all(statement(sql, [])).await? {
                links.push(Link {
                    relationship: rel.name,
                    parent: Id::from_text(row.try_get::<String>("", "parent_id")?),
                    child: Id::from_text(row.try_get::<String>("", "child_id")?),
                });
            }
        }
        let mut aside = Vec::new();
        let sql = format!("SELECT \"id\", \"at\", \"content\" FROM {DELETED}");
        for row in tx.query_all(statement(sql, [])).await? {
            let id = Id::from_text(row.try_get::<String>("", "id")?);
            let content: String = row.try_get("", "content")?;
            aside.push(deleted::from_json(
                self.model,
                id,
                row.try_get("", "at")?,
                &content,
            ));
        }
        Ok(Graph::restore(self.model, entities, links).with_deleted(aside))
    }

    fn rows(&self, graph: &Graph) -> BTreeMap<Id, Row> {
        let parents: HashMap<(&str, &Id), &Id> = graph
            .links()
            .map(|l| ((l.relationship, &l.child), &l.parent))
            .collect();
        graph
            .entities()
            .map(|e| {
                let ty = self.model.entity_type(e.entity_type()).expect("own model");
                let values = self.model.values(ty.name).map(|d| match e.get(d.name) {
                    Some(Value::Text(t)) => Sql::from(t.clone()),
                    Some(Value::Int(i)) => Sql::from(*i),
                    // Constructed entities always hold every value of their type.
                    _ => unreachable!("{} lacks {}", e.id(), d.name),
                });
                let keys = self.foreign_keys(ty).into_iter().map(|s| {
                    let parent = parents.get(&(s.relationship.name, e.id()));
                    Sql::String(parent.map(|p| Box::new(p.as_str().to_owned())))
                });
                (
                    e.id().clone(),
                    (table(ty.name), values.chain(keys).collect()),
                )
            })
            .collect()
    }

    fn join_links<'g>(&self, graph: &'g Graph) -> BTreeSet<&'g Link> {
        let joins: BTreeSet<&str> = self.join_relationships().map(|r| r.name).collect();
        graph
            .links()
            .filter(|l| joins.contains(l.relationship))
            .collect()
    }

    /// Writes what changed between the graph as loaded and as the request left it.
    async fn write(
        &self,
        tx: &impl ConnectionTrait,
        before: &Graph,
        after: &Graph,
    ) -> Result<(), DbErr> {
        tx.execute_unprepared("PRAGMA defer_foreign_keys = ON")
            .await?;
        let (old_rows, new_rows) = (self.rows(before), self.rows(after));
        for (id, (table, _)) in old_rows
            .iter()
            .filter(|(id, _)| !new_rows.contains_key(*id))
        {
            let sql = format!("DELETE FROM {} WHERE \"id\" = ?", quote(table));
            tx.execute(statement(sql, [Sql::from(id.as_str())])).await?;
        }
        let (old_links, new_links) = (self.join_links(before), self.join_links(after));
        for link in old_links.difference(&new_links) {
            let sql = format!(
                "DELETE FROM {} WHERE \"parent_id\" = ? AND \"child_id\" = ?",
                quote(&self.join_table_of(link))
            );
            let ids = [
                Sql::from(link.parent.as_str()),
                Sql::from(link.child.as_str()),
            ];
            tx.execute(statement(sql, ids)).await?;
        }
        for (id, row) in &new_rows {
            if old_rows.get(id) == Some(row) {
                continue;
            }
            let (table, values) = row;
            let ty = after.read(id).expect("row of the graph").entity_type();
            let columns = self.columns(self.model.entity_type(ty).expect("own model"));
            let names: Vec<String> = columns.iter().map(|c| quote(c)).collect();
            let updates: Vec<String> = names
                .iter()
                .map(|n| format!("{n} = excluded.{n}"))
                .collect();
            let sql = if names.is_empty() {
                format!(
                    "INSERT INTO {} (\"id\") VALUES (?) ON CONFLICT (\"id\") DO NOTHING",
                    quote(table)
                )
            } else {
                format!(
                    "INSERT INTO {} (\"id\", {}) VALUES (?{}) ON CONFLICT (\"id\") DO UPDATE SET {}",
                    quote(table),
                    names.join(", "),
                    ", ?".repeat(names.len()),
                    updates.join(", ")
                )
            };
            let params = std::iter::once(Sql::from(id.as_str())).chain(values.iter().cloned());
            tx.execute(statement(sql, params)).await?;
        }
        for link in new_links.difference(&old_links) {
            let sql = format!(
                "INSERT INTO {} (\"parent_id\", \"child_id\") VALUES (?, ?)",
                quote(&self.join_table_of(link))
            );
            let ids = [
                Sql::from(link.parent.as_str()),
                Sql::from(link.child.as_str()),
            ];
            tx.execute(statement(sql, ids)).await?;
        }
        self.write_deleted(tx, before, after).await
    }

    async fn write_deleted(
        &self,
        tx: &impl ConnectionTrait,
        before: &Graph,
        after: &Graph,
    ) -> Result<(), DbErr> {
        let by_id = |graph: &'_ Graph| -> BTreeMap<Id, Deleted> {
            let aside = graph.deleted().map(|d| (d.id.clone(), d.clone()));
            aside.collect()
        };
        let (old, new) = (by_id(before), by_id(after));
        for id in old.keys().filter(|id| !new.contains_key(*id)) {
            let sql = format!("DELETE FROM {DELETED} WHERE \"id\" = ?");
            tx.execute(statement(sql, [Sql::from(id.as_str())])).await?;
        }
        for (id, d) in new.iter().filter(|(id, d)| old.get(*id) != Some(*d)) {
            let sql = format!(
                "INSERT INTO {DELETED} (\"id\", \"at\", \"content\") VALUES (?, ?, ?) \
                 ON CONFLICT (\"id\") DO UPDATE SET \"at\" = excluded.\"at\", \"content\" = excluded.\"content\""
            );
            let row = [
                Sql::from(id.as_str()),
                Sql::from(d.at),
                Sql::from(deleted::to_json(self.model, d)),
            ];
            tx.execute(statement(sql, row)).await?;
        }
        Ok(())
    }

    fn join_table_of(&self, link: &Link) -> String {
        let rel = self
            .model
            .relationships
            .iter()
            .find(|r| r.name == link.relationship)
            .expect("own model");
        join_table(rel)
    }
}

impl Store for GraphStore {
    async fn transaction<T, W>(&self, work: W) -> Result<T, WorkError>
    where
        T: Send,
        W: FnOnce(&mut Graph) -> Result<T, WorkError> + Send,
    {
        let (out, _) = self.transaction_with_events(|g, _| work(g)).await?;
        Ok(out)
    }
}

impl Outbox for GraphStore {
    // shortcut: loads every stored entity per request; fine for reference applications, load by query when stores grow.
    async fn transaction_with_events<T, W>(&self, work: W) -> Result<(T, Vec<Event>), WorkError>
    where
        T: Send,
        W: FnOnce(&mut Graph, &mut Vec<Event>) -> Result<T, WorkError> + Send,
    {
        let tx = self
            .store
            .begin()
            .await
            .map_err(|e| WorkError::Storage(e.kind()))?;
        let before = self.load(&tx).await.map_err(failed)?;
        let mut graph = before.clone();
        let mut events = Vec::new();
        // An error drops `tx`, which rolls the request back.
        let out = work(&mut graph, &mut events)?;
        self.write(&tx, &before, &graph).await.map_err(failed)?;
        for event in &events {
            let sql =
                format!("INSERT INTO {OUTBOX} (\"source\", \"id\", \"envelope\") VALUES (?, ?, ?)");
            let row = [
                Sql::from(event.source.as_str()),
                Sql::from(event.id.as_str()),
                Sql::from(to_cloudevent(event)),
            ];
            tx.execute(statement(sql, row)).await.map_err(failed)?;
        }
        tx.commit().await.map_err(failed)?;
        Ok((out, events))
    }

    async fn pending(&self) -> Result<Vec<Event>, StorageFailure> {
        let sql = format!("SELECT \"envelope\" FROM {OUTBOX} WHERE \"sent\" = 0 ORDER BY \"seq\"");
        let rows = self.store.connection.query_all(statement(sql, [])).await;
        let mut events = Vec::new();
        for row in rows.map_err(kind)? {
            let envelope: String = row.try_get("", "envelope").map_err(kind)?;
            // The adapter wrote the row, so a row it cannot read is a storage failure.
            events.push(from_cloudevent(envelope.as_bytes()).map_err(|_| StorageFailure::Failed)?);
        }
        Ok(events)
    }

    fn mark_sent(&self, event: &Event) -> impl Future<Output = Result<(), StorageFailure>> + Send {
        let sql = format!("UPDATE {OUTBOX} SET \"sent\" = 1 WHERE \"source\" = ? AND \"id\" = ?");
        let key = [
            Sql::from(event.source.as_str()),
            Sql::from(event.id.as_str()),
        ];
        async move {
            self.store
                .connection
                .execute(statement(sql, key))
                .await
                .map_err(kind)?;
            Ok(())
        }
    }
}

/// Committed events, in commit order, until a network acknowledges them.
// shortcut: sent rows are kept forever; prune them when the outbox grows.
const OUTBOX: &str = "\"digitalrust_outbox\"";

/// Deleted entities that can still be brought back, until they are erased.
const DELETED: &str = "\"digitalrust_deleted\"";

fn kind(error: DbErr) -> StorageFailure {
    StoreError(error).kind()
}

fn failed(error: DbErr) -> WorkError {
    WorkError::Storage(kind(error))
}

fn statement(sql: String, values: impl IntoIterator<Item = Sql>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Sqlite, sql, values)
}

fn create(table: &str, columns: &[String]) -> String {
    format!(
        "CREATE TABLE IF NOT EXISTS {} ({})",
        quote(table),
        columns.join(", ")
    )
}

fn table(ty: &str) -> String {
    snake(ty)
}

fn join_table(rel: &Relationship) -> String {
    format!(
        "{}_{}",
        snake(rel.parent.entity_type),
        snake(rel.child.role)
    )
}

fn fk_column(side: &Side) -> String {
    format!("{}_id", snake(side.far.role))
}

/// Model names come from the model's own descriptors, not from callers; quoting keeps keywords such as `date` usable.
fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// `releaseDate` → `release_date`, `URL` → `url`.
fn snake(name: &str) -> String {
    let mut out = String::new();
    let mut previous_lower = false;
    for c in name.chars() {
        if c.is_uppercase() && previous_lower {
            out.push('_');
        }
        previous_lower = c.is_lowercase() || c.is_ascii_digit();
        out.extend(c.to_lowercase());
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn snake_case_names() {
        assert_eq!(super::snake("releaseDate"), "release_date");
        assert_eq!(super::snake("URL"), "url");
        assert_eq!(super::snake("EntityBaseExtended"), "entity_base_extended");
    }
}
