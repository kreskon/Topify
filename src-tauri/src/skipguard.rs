//! Drops a second Next or Previous that lands right after the first.
//!
//! One press sometimes arrives twice: a mouse button whose switch has worn out bounces into a
//! double click, and a media key can reach the app by more than one route. Each copy advanced the
//! queue, so the track after the one asked for started and the one in between was skipped after a
//! second of play. Nobody presses Next twice inside [`WINDOW_MS`] on purpose, so the copy is dropped.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// Presses closer together than this are one press.
pub const WINDOW_MS: u64 = 300;

pub struct SkipGuard {
    origin: Instant,
    /// Milliseconds since `origin` of the last press let through, plus one; 0 = none yet.
    last: AtomicU64,
}

/// Whether a press goes through the guard at all. A Previous that only restarts the playing song
/// does not: a double press of Previous is how people step back past the song, and its second
/// press has to reach the earlier track however quickly it follows.
pub fn guarded(forward: bool, prev_rewinds: bool) -> bool {
    forward || !prev_rewinds
}

impl SkipGuard {
    pub fn new() -> Self {
        Self { origin: Instant::now(), last: AtomicU64::new(0) }
    }

    /// Whether a press now goes through. A dropped press does not move the window: a bouncing
    /// switch firing every 200 ms would otherwise keep every later press out too.
    pub fn allow(&self) -> bool {
        self.allow_at(self.origin.elapsed().as_millis() as u64)
    }

    fn allow_at(&self, now_ms: u64) -> bool {
        let stamp = now_ms + 1;
        let mut last = self.last.load(Ordering::SeqCst);
        loop {
            if last != 0 && stamp.saturating_sub(last) < WINDOW_MS {
                return false;
            }
            match self.last.compare_exchange(last, stamp, Ordering::SeqCst, Ordering::SeqCst) {
                Ok(_) => return true,
                Err(seen) => last = seen,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_and_a_track_changing_previous_are_guarded() {
        assert!(guarded(true, false));
        assert!(guarded(true, true));
        assert!(guarded(false, false));
    }

    #[test]
    fn a_previous_that_only_restarts_the_song_is_not_guarded() {
        assert!(!guarded(false, true));
    }

    #[test]
    fn first_press_goes_through() {
        assert!(SkipGuard::new().allow_at(0));
    }

    #[test]
    fn a_second_press_inside_the_window_is_dropped() {
        let g = SkipGuard::new();
        assert!(g.allow_at(1_000));
        assert!(!g.allow_at(1_000 + WINDOW_MS - 1));
    }

    #[test]
    fn a_press_after_the_window_goes_through() {
        let g = SkipGuard::new();
        assert!(g.allow_at(1_000));
        assert!(g.allow_at(1_000 + WINDOW_MS));
    }

    #[test]
    fn a_dropped_press_does_not_extend_the_window() {
        let g = SkipGuard::new();
        assert!(g.allow_at(1_000));
        assert!(!g.allow_at(1_200));
        assert!(g.allow_at(1_000 + WINDOW_MS));
    }

    #[test]
    fn two_presses_at_once_let_exactly_one_through() {
        let g = std::sync::Arc::new(SkipGuard::new());
        let passed: usize = (0..8)
            .map(|_| {
                let g = g.clone();
                std::thread::spawn(move || g.allow_at(5_000) as usize)
            })
            .map(|h| h.join().unwrap())
            .sum();
        assert_eq!(passed, 1);
    }
}
