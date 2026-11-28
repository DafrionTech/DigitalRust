//! Reference mapping for Filmology's two Movie-to-Date roles.

use sea_orm::{ActiveModelTrait, ConnectionTrait, DbErr, EntityTrait, Schema, Set};

pub mod date {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "film_date")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        pub year: i32,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

pub mod movie {
    use sea_orm::entity::prelude::*;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "movie")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub id: String,
        pub release_date_id: String,
        pub premiere_date_id: Option<String>,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {
        #[sea_orm(
            belongs_to = "super::date::Entity",
            from = "Column::ReleaseDateId",
            to = "super::date::Column::Id",
            on_delete = "Restrict"
        )]
        ReleaseDate,
        #[sea_orm(
            belongs_to = "super::date::Entity",
            from = "Column::PremiereDateId",
            to = "super::date::Column::Id",
            on_delete = "Restrict"
        )]
        PremiereDate,
    }

    impl ActiveModelBehavior for ActiveModel {}
}

/// Bootstrap a fresh example database from the same mappings used for writes.
pub async fn create_schema(db: &impl ConnectionTrait) -> Result<(), DbErr> {
    let backend = db.get_database_backend();
    let schema = Schema::new(backend);
    for create in [
        schema.create_table_from_entity(date::Entity),
        schema.create_table_from_entity(movie::Entity),
    ] {
        db.execute(backend.build(&create)).await?;
    }
    Ok(())
}

pub async fn insert_date(db: &impl ConnectionTrait, id: &str, year: i32) -> Result<(), DbErr> {
    date::ActiveModel {
        id: Set(id.to_owned()),
        year: Set(year),
    }
    .insert(db)
    .await?;
    Ok(())
}

pub async fn insert_movie(
    db: &impl ConnectionTrait,
    id: &str,
    release: &str,
    premiere: Option<&str>,
) -> Result<(), DbErr> {
    movie::ActiveModel {
        id: Set(id.to_owned()),
        release_date_id: Set(release.to_owned()),
        premiere_date_id: Set(premiere.map(str::to_owned)),
    }
    .insert(db)
    .await?;
    Ok(())
}

/// A missing movie returns None. A database error is propagated to the caller.
pub async fn movie_dates(
    db: &impl ConnectionTrait,
    id: &str,
) -> Result<Option<(String, Option<String>)>, DbErr> {
    Ok(movie::Entity::find_by_id(id)
        .one(db)
        .await?
        .map(|row| (row.release_date_id, row.premiere_date_id)))
}
