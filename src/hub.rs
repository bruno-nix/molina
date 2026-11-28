//! hub.rs - shares the database and "something changed" news between screens.
//!
//! Every screen (Library, Practice, Reports) needs the database. And when one
//! screen changes data (for example you finish studying), the other screens
//! must redraw. The Hub holds the connection and a list of "redraw" callbacks.

use rusqlite::Connection;
use std::cell::RefCell;
use std::rc::Rc;

pub struct Hub {
    /// The one database connection everybody uses.
    pub conn: Connection,
    /// Functions to call when data changes.
    listeners: RefCell<Vec<Box<dyn Fn()>>>,
}

impl Hub {
    /// Creates a hub. `Rc` lets many screens own it at once.
    pub fn new(conn: Connection) -> Rc<Hub> {
        Rc::new(Hub { conn, listeners: RefCell::new(Vec::new()) })
    }

    /// A screen calls this to say "redraw me when data changes".
    pub fn listen(&self, callback: impl Fn() + 'static) {
        self.listeners.borrow_mut().push(Box::new(callback));
    }

    /// Call this after changing data. Every screen redraws.
    pub fn changed(&self) {
        for callback in self.listeners.borrow().iter() {
            callback();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn calls_every_listener() {
        let hub = Hub::new(Connection::open_in_memory().unwrap());
        let count = Rc::new(Cell::new(0));
        for _ in 0..2 {
            let c = count.clone();
            hub.listen(move || c.set(c.get() + 1));
        }
        hub.changed();
        assert_eq!(count.get(), 2);
    }
}
