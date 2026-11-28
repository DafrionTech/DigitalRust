//! DUK §2 `dionysus-gallery`: the Rune client's own views in every reference state, with a bar
//! that steps through the states and switches theme, appearance, density and motion at run time.
//! `cargo run --bin dionysus-gallery`; headless as the client: `-- --scene NAME --snap out.png`.

#![forbid(unsafe_code)]

fn main() {
    rune::run(dionysus_ui_rune::spec(true));
}
