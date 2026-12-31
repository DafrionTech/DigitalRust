//! Filmology's controllers and their public operations, hand-written (Aphrodites reference §5).

use crate::filmology::MODEL;
use crate::filmology_rules::RULES;
use digitalrust_core::action_key::ActionKey;
use digitalrust_core::concept::Value;
use digitalrust_core::id::Id;
use digitalrust_core::operation::{Field, FieldType, Input, Operation, Output, OutputType, id};
use digitalrust_runtime::configuration::LiveSettings;
use digitalrust_runtime::dispatcher::{Controller, Dispatcher};
use digitalrust_runtime::persistence::Outbox;
use digitalrust_runtime::rules;
use std::sync::Arc;

/// From MovieController to CatalogueController: `read_director` runs the method of that name.
pub const READ_DIRECTOR: ActionKey = ActionKey {
    action: "read_director",
    context: "",
    target: "CatalogueController",
    method: "",
    component: "",
    decorator: "",
};

fn op(name: &str, ids: &[&str], output: OutputType) -> Operation {
    Operation {
        name: name.into(),
        input: ids
            .iter()
            .map(|n| Field::required(*n, FieldType::Id))
            .collect(),
        output,
    }
}

fn arg(input: &Input, name: &str) -> Id {
    id(input, name).expect("checked input has its required identifiers")
}

pub fn movie_controller() -> Controller {
    Controller::new("MovieController")
        .crud(&MODEL, "Movie")
        .operation(
            op("add_cast", &["movie", "actor"], OutputType::Nothing),
            |w, i| {
                w.graph.attach(&arg(i, "movie"), "cast", &arg(i, "actor"))?;
                Ok(Output::Nothing)
            },
        )
        .operation(
            op("remove_cast", &["movie", "actor"], OutputType::Nothing),
            |w, i| {
                w.graph.detach(&arg(i, "movie"), "cast", &arg(i, "actor"))?;
                Ok(Output::Nothing)
            },
        )
        .operation(
            op("set_premiere_date", &["movie", "date"], OutputType::Nothing),
            |w, i| {
                w.graph
                    .replace(&arg(i, "movie"), "premiereDate", &arg(i, "date"))?;
                Ok(Output::Nothing)
            },
        )
        .operation(
            op("clear_premiere_date", &["movie"], OutputType::Nothing),
            |w, i| {
                let movie = arg(i, "movie");
                for date in w.graph.related(&movie, "premiereDate")? {
                    w.graph.detach(&movie, "premiereDate", &date)?;
                }
                Ok(Output::Nothing)
            },
        )
        // Reads the movie and raises `read_director`; the director itself is read by CatalogueController.
        .operation(
            op(
                "read_movie_director",
                &["movie"],
                OutputType::Entity("Director"),
            ),
            |w, i| {
                let movie = arg(i, "movie");
                if w.graph.read(&movie).is_none() {
                    return Ok(Output::Entity(None));
                }
                let Some(director) = w.graph.related(&movie, "director")?.pop() else {
                    return Ok(Output::Entity(None));
                };
                let input = Input::from([("id".to_owned(), Value::text(director.as_str()))]);
                w.raise("read_director", &input)
            },
        )
}

/// Its `read_director` operation is also the method [`READ_DIRECTOR`] leads to.
pub fn catalogue_controller() -> Controller {
    Controller::new("CatalogueController")
        .crud(&MODEL, "Date")
        .crud(&MODEL, "Director")
        .crud(&MODEL, "Actor")
}

/// Filmology on `store`, with its two production rules as declared.
pub fn dispatcher<S: Outbox>(store: S) -> Dispatcher<S> {
    controllers(store).rules(|before, after| rules::evaluate(&RULES, before, after))
}

/// [`dispatcher`], where every delete can be undone (ADR-035): the reference's operations, and an
/// `undelete_` for each of its `delete_`. The reference itself names no such operation.
pub fn undoable_dispatcher<S: Outbox>(store: S) -> Dispatcher<S> {
    let movies = movie_controller().undoable_delete("Movie");
    let catalogue = ["Date", "Director", "Actor"]
        .into_iter()
        .fold(catalogue_controller(), Controller::undoable_delete);
    assembled(store, movies, catalogue)
        .rules(|before, after| rules::evaluate(&RULES, before, after))
}

/// Filmology on `store`, with the rules in effect in `live` (6.1). Each request takes the rules
/// once, so it sees one rule version even while the twin changes one.
pub fn live_dispatcher<S: Outbox>(store: S, live: Arc<LiveSettings>) -> Dispatcher<S> {
    controllers(store).rules(move |before, after| rules::evaluate(&live.rules(), before, after))
}

fn controllers<S: Outbox>(store: S) -> Dispatcher<S> {
    assembled(store, movie_controller(), catalogue_controller())
}

fn assembled<S: Outbox>(store: S, movies: Controller, catalogue: Controller) -> Dispatcher<S> {
    Dispatcher::new(store)
        .controller(movies)
        .controller(catalogue)
        .action_key(READ_DIRECTOR)
}
