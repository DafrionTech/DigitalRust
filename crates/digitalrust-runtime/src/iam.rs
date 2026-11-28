//! Identity and access management: the access filter, Step 2 (Aphrodites 2.13).
//!
//! The dispatcher asks [`AccessFilter::check`] after it has found the operation and before the
//! method runs. A component no permission is granted for is open to everyone, and says so through
//! [`AccessFilter::unrestricted`].

use digitalrust_core::operation::Refused;
use std::collections::{BTreeMap, BTreeSet};

/// Who sends a request, as an interface has established it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Caller {
    Anonymous,
    Named(String),
}

impl Caller {
    pub fn named(name: impl Into<String>) -> Self {
        Self::Named(name.into())
    }
}

/// The permission for one public operation of a component (rule G5): `component.operation`.
pub fn permission(component: &str, operation: &str) -> String {
    format!("{component}.{operation}")
}

/// The access filter with a local identity provider: a configured map from caller to permissions.
// shortcut: identities and grants are configured in code; add an identity-provider trait for OIDC or federation in Phase 4.
#[derive(Clone, Debug, Default)]
pub struct AccessFilter {
    grants: BTreeMap<Caller, BTreeSet<(String, String)>>,
}

impl AccessFilter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Gives `caller` the permission for `operation` of `component`. From then on the component is restricted.
    pub fn grant(
        mut self,
        caller: Caller,
        component: impl Into<String>,
        operation: impl Into<String>,
    ) -> Self {
        self.grants
            .entry(caller)
            .or_default()
            .insert((component.into(), operation.into()));
        self
    }

    /// True while no permission of `component` is granted to anyone: every public operation is allowed.
    pub fn unrestricted(&self, component: &str) -> bool {
        !self.grants.values().flatten().any(|(c, _)| c == component)
    }

    /// Whether `caller` may perform `operation` of `component`. Call it before the method runs.
    pub fn check(&self, caller: &Caller, component: &str, operation: &str) -> Result<(), Refused> {
        let held = self.grants.get(caller).is_some_and(|permissions| {
            permissions
                .iter()
                .any(|(c, o)| c == component && o == operation)
        });
        if held || self.unrestricted(component) {
            Ok(())
        } else {
            Err(Refused::NotAllowed)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatcher::{Controller, Dispatcher};
    use crate::persistence::MemoryStore;
    use digitalrust_core::entity::Model;
    use digitalrust_core::operation::{Ending, Input, Operation, Output, OutputType};
    use std::future::Future;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::task::{Context, Poll, Waker};

    static MODEL: Model = Model {
        types: &[],
        relationships: &[],
    };

    /// Enough of an executor for a [`MemoryStore`], whose work is ready at once.
    fn ready<F: Future>(future: F) -> F::Output {
        let mut future = std::pin::pin!(future);
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(output) => output,
            Poll::Pending => panic!("a memory store never waits"),
        }
    }

    /// The dispatcher order of §2 step 2: the filter answers before `dispatch` reaches the method.
    fn call(
        filter: &AccessFilter,
        dispatcher: &Dispatcher<MemoryStore>,
        caller: &Caller,
    ) -> Ending {
        match filter.check(caller, "inquiry", "ping") {
            Ok(()) => ready(dispatcher.dispatch("ping", Input::new())),
            Err(refused) => Ending::Refused(refused),
        }
    }

    fn probed() -> (Dispatcher<MemoryStore>, Arc<AtomicUsize>) {
        let runs = Arc::new(AtomicUsize::new(0));
        let probe = runs.clone();
        let ping = Operation {
            name: "ping".into(),
            input: vec![],
            output: OutputType::Nothing,
        };
        let controller = Controller::new("inquiry").operation(ping, move |_, _| {
            probe.fetch_add(1, Ordering::SeqCst);
            Ok(Output::Nothing)
        });
        (
            Dispatcher::new(MemoryStore::new(&MODEL)).controller(controller),
            runs,
        )
    }

    // Reviewer check 6.
    #[test]
    fn open_until_a_permission_is_granted_then_only_its_holder_may_call() {
        let (dispatcher, runs) = probed();
        let (alice, bob) = (Caller::named("alice"), Caller::named("bob"));

        let open = AccessFilter::new();
        assert!(open.unrestricted("inquiry"));
        assert_eq!(
            call(&open, &dispatcher, &bob),
            Ending::Result(Output::Nothing)
        );
        assert_eq!(runs.load(Ordering::SeqCst), 1);

        let restricted = AccessFilter::new().grant(alice.clone(), "inquiry", "ping");
        assert!(!restricted.unrestricted("inquiry"));
        assert!(restricted.unrestricted("policy"));
        for other in [&bob, &Caller::Anonymous] {
            assert_eq!(
                call(&restricted, &dispatcher, other),
                Ending::Refused(Refused::NotAllowed)
            );
        }
        assert_eq!(runs.load(Ordering::SeqCst), 1, "the method did not run");

        assert_eq!(
            call(&restricted, &dispatcher, &alice),
            Ending::Result(Output::Nothing)
        );
        assert_eq!(runs.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_permission_covers_one_operation_of_one_component() {
        let alice = Caller::named("alice");
        let filter = AccessFilter::new().grant(alice.clone(), "inquiry", "ping");
        assert_eq!(
            filter.check(&alice, "inquiry", "read_customer"),
            Err(Refused::NotAllowed)
        );
        assert_eq!(filter.check(&alice, "policy", "ping"), Ok(()));
        assert_eq!(permission("inquiry", "ping"), "inquiry.ping");
    }
}
