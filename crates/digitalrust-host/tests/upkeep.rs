//! What was deleted is erased on the host's timer (ADR-035).

use digitalrust_conformance::filmology::MODEL;
use digitalrust_conformance::filmology_app;
use digitalrust_host::upkeep::erase_every;
use digitalrust_runtime::persistence::{MemoryStore, StorageFailure, Store};
use std::cell::RefCell;
use std::time::Duration;

#[tokio::test]
async fn old_deletes_are_erased_on_a_timer_and_a_failure_is_tried_again() {
    let films = filmology_app::undoable_dispatcher(MemoryStore::new(&MODEL));
    let store = films.store();
    let (old, new) = store
        .transaction(|g| {
            let old = g.create("Actor", [], vec![])?;
            let new = g.create("Actor", [], vec![])?;
            g.set_aside(&old, 1)?;
            g.set_aside(&new, digitalrust_core::clock::now_ms())?;
            Ok((old, new))
        })
        .await
        .unwrap();
    store.fail_with(Some(StorageFailure::Busy));

    let (erased, warned) = (RefCell::new(Vec::new()), RefCell::new(0));
    let upkeep = erase_every(
        &films,
        Duration::from_millis(5),
        |gone| erased.borrow_mut().extend(gone.into_iter().map(|d| d.id)),
        |_| {
            *warned.borrow_mut() += 1;
            store.fail_with(None);
        },
    );
    tokio::time::timeout(Duration::from_millis(200), upkeep)
        .await
        .unwrap_err();
    assert_eq!((erased.take(), warned.take()), (vec![old], 1));
    let kept = store
        .transaction(|g| Ok(g.deleted().map(|d| d.id.clone()).collect::<Vec<_>>()))
        .await;
    assert_eq!(kept, Ok(vec![new]));
}
