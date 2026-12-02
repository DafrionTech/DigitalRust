//! The hand-written Filmology client as one [`AppDescription`]: exactly the tables the client
//! hard-coded before ADR-019. Its operation names follow [`Kind::crud`]'s convention; its server
//! controllers, page action and relationship offers are Filmology's own.

use crate::description::{AppDescription, Kind, Offer, PageAction, RoleAction, Standard};
use digitalrust_client_core::transport::OperationRef;
use digitalrust_conformance::filmology::MODEL;
use digitalrust_conformance::filmology_app::dispatcher;
use digitalrust_runtime::persistence::MemoryStore;
use std::ops::Deref;
use std::sync::LazyLock;

static FILMOLOGY: LazyLock<AppDescription> = LazyLock::new(|| AppDescription {
    title: "Filmology",
    component: crate::transport::COMPONENT,
    model: &MODEL,
    operations: dispatcher(MemoryStore::new(&MODEL)).operations().cloned().collect(),
    // Poster has no public operation, so no views (reference section 4).
    kinds: vec![
        Kind { ty: "Movie", client: "MovieClient", server: "MovieController", read: "read_movie", list: "list_movie", create: "create_movie", update: "update_movie", delete: "delete_movie", open: "open_movie", pick: "pick_movie", new: "new_movie", plural: "Movies" },
        Kind { ty: "Date", client: "DateClient", server: "CatalogueController", read: "read_date", list: "list_date", create: "create_date", update: "update_date", delete: "delete_date", open: "open_date", pick: "pick_date", new: "new_date", plural: "Dates" },
        Kind { ty: "Director", client: "DirectorClient", server: "CatalogueController", read: "read_director", list: "list_director", create: "create_director", update: "update_director", delete: "delete_director", open: "open_director", pick: "pick_director", new: "new_director", plural: "Directors" },
        Kind { ty: "Actor", client: "ActorClient", server: "CatalogueController", read: "read_actor", list: "list_actor", create: "create_actor", update: "update_actor", delete: "delete_actor", open: "open_actor", pick: "pick_actor", new: "new_actor", plural: "Actors" },
    ],
    // Reference section 5: through the server, then to the director's detail on its answer.
    page_actions: vec![PageAction { client: "MovieClient", action: "show_director", label: "Director", operation: movie_op("read_movie_director"), then: Some("DirectorClient") }],
    // From a date's or director's end, selecting a movie updates that movie; from an actor's end,
    // attaching or detaching a movie is `add_cast` or `remove_cast` on that movie.
    role_actions: vec![
        RoleAction { client: "MovieClient", role: "releaseDate", offer: Offer::Select, action: "select_releaseDate", operation: movie_op("update_movie"), far: Some("releaseDate"), near: None },
        RoleAction { client: "MovieClient", role: "director", offer: Offer::Select, action: "select_director", operation: movie_op("update_movie"), far: Some("director"), near: None },
        RoleAction { client: "MovieClient", role: "premiereDate", offer: Offer::Select, action: "select_premiereDate", operation: movie_op("set_premiere_date"), far: Some("date"), near: None },
        RoleAction { client: "MovieClient", role: "premiereDate", offer: Offer::Clear, action: "clear_premiereDate", operation: movie_op("clear_premiere_date"), far: None, near: None },
        RoleAction { client: "MovieClient", role: "cast", offer: Offer::Attach, action: "attach_cast", operation: movie_op("add_cast"), far: Some("actor"), near: None },
        RoleAction { client: "MovieClient", role: "cast", offer: Offer::Detach, action: "detach_cast", operation: movie_op("remove_cast"), far: Some("actor"), near: None },
        RoleAction { client: "DateClient", role: "released", offer: Offer::Select, action: "select_released", operation: movie_op("update_movie"), far: None, near: Some("releaseDate") },
        RoleAction { client: "DateClient", role: "premiered", offer: Offer::Select, action: "select_premiered", operation: movie_op("update_movie"), far: None, near: Some("premiereDate") },
        RoleAction { client: "DirectorClient", role: "movies", offer: Offer::Select, action: "select_movies", operation: movie_op("update_movie"), far: None, near: Some("director") },
        RoleAction { client: "ActorClient", role: "appearsIn", offer: Offer::Attach, action: "attach_appearsIn", operation: movie_op("add_cast"), far: None, near: Some("actor") },
        RoleAction { client: "ActorClient", role: "appearsIn", offer: Offer::Detach, action: "detach_appearsIn", operation: movie_op("remove_cast"), far: None, near: Some("actor") },
    ],
    // Filmology declares no label; name, year or file name stand in, one per type that has it.
    labels: vec![("Movie", "name"), ("Date", "year"), ("Director", "name"), ("Actor", "name"), ("Poster", "fileName")],
    hints: Vec::new(),
    columns: Vec::new(),
    standard: Standard::ALL,
    // The work scenario's step 5 creates a movie with only its name: the server's defaults fill
    // its required date, director and poster (Aphrodites 1.7).
    choose_required: false,
});

const fn movie_op(method: &'static str) -> OperationRef {
    OperationRef { controller: "MovieController", method }
}

pub fn description() -> &'static AppDescription {
    &FILMOLOGY
}

/// Filmology's kinds, indexable as the former `KINDS` table was.
pub struct Kinds;

impl Deref for Kinds {
    type Target = [Kind];
    fn deref(&self) -> &[Kind] {
        &FILMOLOGY.kinds
    }
}

impl IntoIterator for &Kinds {
    type Item = &'static Kind;
    type IntoIter = std::slice::Iter<'static, Kind>;
    fn into_iter(self) -> Self::IntoIter {
        FILMOLOGY.kinds.iter()
    }
}

pub static KINDS: Kinds = Kinds;
