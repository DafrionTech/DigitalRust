//! The Filmology client on Rune; see the library for flags.

#![forbid(unsafe_code)]

fn main() {
    rune::run(dionysus_ui_rune::spec(false));
}
