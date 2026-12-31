//! affectUI's icons: thin lines with round caps on a 16 unit square, drawn in the ink of the
//! element that shows them.

use rune::Icon;

/// `icon!(NAME, "body")`: a 16 unit icon stroked 1.4 wide; `icon!(NAME, width, "body")` for another.
macro_rules! icon {
    ($(#[$doc:meta])* $name:ident, $body:literal) => { icon!($(#[$doc])* $name, "1.4", $body); };
    ($(#[$doc:meta])* $name:ident, $width:literal, $body:literal) => {
        $(#[$doc])*
        pub static $name: Icon = Icon {
            name: concat!("affect-", stringify!($name)),
            view: 16.0,
            body: concat!(r#"<g fill="none" stroke="currentColor" stroke-width=""#, $width, r#"" stroke-linecap="round" stroke-linejoin="round">"#, $body, "</g>"),
        };
    };
}
#[allow(unused_imports)] // for components that draw icons of their own
pub(crate) use icon;

icon!(CHEVRON, "1.5", r#"<path d="M4.5 6.25 8 9.75l3.5-3.5"/>"#);
icon!(COPY, r#"<rect x="5.25" y="5.25" width="8" height="8" rx="2"/><path d="M10.75 5.25v-1a1.5 1.5 0 0 0-1.5-1.5h-4.5a2 2 0 0 0-2 2v4.5a1.5 1.5 0 0 0 1.5 1.5h1"/>"#);
icon!(RETRY, "1.5", r#"<path d="M2.75 8a5.25 5.25 0 1 0 1.6-3.77"/><path d="M2.5 2.5v2.75h2.75"/>"#);
icon!(WRENCH, r#"<path d="M10.2 2.4a3.5 3.5 0 0 0-4.3 4.6L2.6 10.3a1.4 1.4 0 0 0 2 2L7.9 9a3.5 3.5 0 0 0 4.6-4.3l-2 2-1.6-.4-.4-1.6 1.7-2.3Z"/>"#);
icon!(SEARCH, r#"<circle cx="7" cy="7" r="4.25"/><path d="m10.25 10.25 3 3"/>"#);
icon!(PAGE, r#"<path d="M4 2.5h5l3 3v7a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1Z"/><path d="M9 2.5v3h3M5.5 8.5h4M5.5 11h2.5"/>"#);
icon!(ERROR, "1.5", r#"<circle cx="8" cy="8" r="6"/><path d="M8 5v3.4M8 10.9v.1"/>"#);
icon!(RING, "1.6", r#"<circle cx="8" cy="8" r="5.75"/>"#);
icon!(ARC, "1.6", r#"<path d="M8 2.25a5.75 5.75 0 0 1 5.75 5.75"/>"#);

/// A filled disc with a tick cut out of it.
pub static DONE: Icon = Icon {
    name: "affect-DONE",
    view: 16.0,
    body: r#"<path fill="currentColor" fill-rule="evenodd" d="M8 1.5a6.5 6.5 0 1 1 0 13 6.5 6.5 0 0 1 0-13Zm3.2 5.17a.7.7 0 0 0-1.02-.96L7.09 8.99 5.8 7.7a.7.7 0 0 0-.99.99l1.8 1.8a.7.7 0 0 0 1-.02l3.6-3.8Z"/>"#,
};

/// A filled triangle with an exclamation mark cut out of it.
pub static ALERT: Icon = Icon {
    name: "affect-ALERT",
    view: 16.0,
    body: r#"<path fill="currentColor" fill-rule="evenodd" d="M6.7 2.3a1.5 1.5 0 0 1 2.6 0l5.4 9.4a1.5 1.5 0 0 1-1.3 2.3H2.6a1.5 1.5 0 0 1-1.3-2.3L6.7 2.3Zm1.3 2.8a.7.7 0 0 0-.7.7V9a.7.7 0 0 0 1.4 0V5.8a.7.7 0 0 0-.7-.7Zm0 5.4a.8.8 0 1 0 0 1.6.8.8 0 0 0 0-1.6Z"/>"#,
};

/// A filled disc with an exclamation mark cut out of it.
pub static FAILED: Icon = Icon {
    name: "affect-FAILED",
    view: 16.0,
    body: r#"<path fill="currentColor" fill-rule="evenodd" d="M8 1.5a6.5 6.5 0 1 1 0 13 6.5 6.5 0 0 1 0-13Zm0 2.8a.7.7 0 0 0-.7.7v3.4a.7.7 0 0 0 1.4 0V5a.7.7 0 0 0-.7-.7Zm0 5.8a.8.8 0 1 0 0 1.6.8.8 0 0 0 0-1.6Z"/>"#,
};
