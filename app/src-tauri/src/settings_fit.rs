//! The Settings window fits each pane's height, until the person resizes it
//! themselves. Opening Settings again goes back to the default width and fitting.
//!
//! The app's own resizes come back as resize events too, so it remembers the
//! sizes it asked for: a resize that matches none of them came from the person.

use std::sync::Mutex;

pub const WIDTH: f64 = 860.0;
pub const MIN_HEIGHT: f64 = 420.0;
/// Rounding between logical and physical pixels.
const SLACK: f64 = 2.0;
/// Sizes asked for but not yet seen back; a few at most, since fits only follow tab changes.
const KEEP: usize = 8;

#[derive(Default)]
pub struct Fit {
    asked: Vec<(f64, f64)>,
    last: Option<(f64, f64)>,
    manual: bool,
}

fn same((aw, ah): (f64, f64), (bw, bh): (f64, f64)) -> bool {
    (aw - bw).abs() <= SLACK && (ah - bh).abs() <= SLACK
}

impl Fit {
    /// Settings opened again with the window at `w`×`h`: fitting again.
    pub fn reopen(&mut self, w: f64, h: f64) {
        self.manual = false;
        self.asked.clear();
        self.last = Some((w, h));
    }

    /// The height to give the window for a pane needing `content` (logical px),
    /// with `room` px free below the window's top. None once the person resized it.
    /// The caller must `expect` the size it then sets.
    pub fn height_for(&self, content: f64, room: f64) -> Option<f64> {
        if self.manual {
            return None;
        }
        Some(content.ceil().min(room).max(MIN_HEIGHT))
    }

    /// The app is about to set this size.
    pub fn expect(&mut self, w: f64, h: f64) {
        self.asked.push((w, h));
        if self.asked.len() > KEEP {
            self.asked.remove(0);
        }
    }

    /// The window now has this size (logical px), while shown. The same size
    /// again (shown, moved, a repeated event) changes nothing.
    pub fn resized(&mut self, w: f64, h: f64) {
        if self.last.is_some_and(|l| same(l, (w, h))) {
            return;
        }
        self.last = Some((w, h));
        match self.asked.iter().position(|&a| same(a, (w, h))) {
            Some(i) => {
                self.asked.drain(..=i); // older sizes were passed on the way
            }
            None => self.manual = true,
        }
    }

    #[cfg(test)]
    fn is_manual(&self) -> bool {
        self.manual
    }
}

/// Shared between the window's resize events and the page's fit requests.
#[derive(Default)]
pub struct FitState(pub Mutex<Fit>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_the_pane_within_the_screen_and_the_minimum() {
        let f = Fit::default();
        assert_eq!(f.height_for(604.2, 900.0), Some(605.0));
        assert_eq!(f.height_for(300.0, 900.0), Some(MIN_HEIGHT));
        assert_eq!(f.height_for(800.0, 700.0), Some(700.0)); // the pane scrolls instead
    }

    #[test]
    fn its_own_resizes_dont_count_as_the_persons() {
        let mut f = Fit::default();
        f.expect(WIDTH, 605.0);
        f.resized(WIDTH, 605.4); // rounding
        assert!(!f.is_manual());
        assert!(f.height_for(470.0, 900.0).is_some());
    }

    #[test]
    fn quick_tab_changes_report_sizes_late_and_skip_some() {
        let mut f = Fit::default();
        f.expect(WIDTH, 470.0);
        f.expect(WIDTH, 605.0);
        f.expect(WIDTH, 480.0);
        f.resized(WIDTH, 605.0); // the first one was never reported
        f.resized(WIDTH, 480.0);
        assert!(!f.is_manual());
    }

    #[test]
    fn a_size_it_didnt_ask_for_stops_fitting_until_reopened() {
        let mut f = Fit::default();
        f.expect(WIDTH, 605.0);
        f.resized(WIDTH, 605.0);
        f.resized(WIDTH, 700.0); // the person dragged the edge
        assert!(f.is_manual());
        assert_eq!(f.height_for(470.0, 900.0), None);
        f.resized(WIDTH, 605.0); // even back to an old size: still theirs
        assert!(f.is_manual());
        f.reopen(WIDTH, 605.0);
        assert!(!f.is_manual());
        assert_eq!(f.height_for(470.0, 900.0), Some(470.0));
    }

    #[test]
    fn a_width_change_counts_too() {
        let mut f = Fit::default();
        f.expect(WIDTH, 605.0);
        f.resized(1000.0, 605.0);
        assert!(f.is_manual());
    }

    #[test]
    fn the_same_size_again_is_not_a_resize() {
        let mut f = Fit::default();
        f.reopen(WIDTH, 620.0);
        f.resized(WIDTH, 620.0); // shown
        f.expect(WIDTH, 605.0);
        f.resized(WIDTH, 605.0);
        f.resized(WIDTH, 605.0); // reported twice
        assert!(!f.is_manual());
    }
}
