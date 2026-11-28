//! Action keys between controllers (Aphrodites 1.15), and between components (2.4, 2.5).

/// When `action` happens in `context`, `method` of the `target` controller runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionKey {
    /// Empty fits any action.
    pub action: &'static str,
    /// The controller the action happens in. Empty fits any.
    pub context: &'static str,
    pub target: &'static str,
    /// Empty means the method named like the action. In another component: one of its public operations.
    pub method: &'static str,
    /// Empty: `target` is a controller of this component. Otherwise the identifier of the component
    /// whose public operation runs, and `target` is not used (2.4).
    pub component: &'static str,
    /// Empty: the call stays in this framework. Otherwise the network it goes over, such as `rest` (2.5).
    pub decorator: &'static str,
}

impl ActionKey {
    pub fn fits(&self, action: &str, context: &str) -> bool {
        (self.action.is_empty() || self.action == action)
            && (self.context.is_empty() || self.context == context)
    }

    /// The method that runs for `action`.
    pub fn method<'a>(&self, action: &'a str) -> &'a str {
        if self.method.is_empty() {
            action
        } else {
            self.method
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ActionKey;

    #[test]
    fn empty_fields_fit_any_and_name_the_method_after_the_action() {
        let key = ActionKey {
            action: "read_director",
            context: "",
            target: "CatalogueController",
            method: "",
            component: "",
            decorator: "",
        };
        assert!(key.fits("read_director", "MovieController"));
        assert!(!key.fits("read_actor", "MovieController"));
        assert_eq!(key.method("read_director"), "read_director");
        let any = ActionKey {
            action: "",
            context: "MovieController",
            method: "lookup",
            ..key
        };
        assert!(any.fits("whatever", "MovieController"));
        assert!(!any.fits("whatever", "CatalogueController"));
        assert_eq!(any.method("whatever"), "lookup");
    }
}
