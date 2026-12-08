//! The wizard's close button: the first click asks the page to save and hide;
//! if the page doesn't (it failed to load, or is stuck), the next click hides it anyway.

use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Default)]
pub struct CloseGuard(AtomicU32);

#[derive(Debug, PartialEq)]
pub enum CloseAction {
    AskPage,
    HideNow,
}

impl CloseGuard {
    /// The page handled it (window hidden): the next close asks the page again.
    pub fn reset(&self) {
        self.0.store(0, Ordering::SeqCst);
    }

    pub fn on_close_requested(&self) -> CloseAction {
        if self.0.fetch_add(1, Ordering::SeqCst) == 0 {
            CloseAction::AskPage
        } else {
            CloseAction::HideNow
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_close_asks_the_page_second_hides() {
        let g = CloseGuard::default();
        assert_eq!(g.on_close_requested(), CloseAction::AskPage);
        assert_eq!(g.on_close_requested(), CloseAction::HideNow);
        assert_eq!(g.on_close_requested(), CloseAction::HideNow);
    }
}
