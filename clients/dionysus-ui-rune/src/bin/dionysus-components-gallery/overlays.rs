//! What opens over the page: menus, dialogs, hover cards.

use super::Item;
use rune::Tx;

pub const ITEMS: &[Item] = &[];

#[derive(Default)]
pub struct Demo;

impl Demo {
    pub fn poll(&mut self, _now: f64, _tx: &mut Tx) -> bool {
        false
    }
}
