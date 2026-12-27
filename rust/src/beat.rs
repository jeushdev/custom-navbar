//! One clock for everything that moves. Windows puts the whole screen together again for each moment at which something
//! changes, so things that change together cost it much less than things that each have a timer.
use std::cell::RefCell;
use std::time::Instant;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SendMessageW, SetTimer, WM_TIMER};

/// Timers come a little early or late, by up to 16 ms.
const EARLY: u64 = 8;

#[derive(Clone, Copy)]
struct Part {
    window: isize,
    timer: usize,
    period: u64,
    last: u64,
}

struct Beat {
    start: Instant,
    parts: Vec<Part>,
    clock: usize,
}

thread_local!(static BEAT: RefCell<Beat> = RefCell::new(Beat { start: Instant::now(), parts: vec![], clock: 0 }));

/// Sends WM_TIMER with this number to the window every so many milliseconds, or no longer with 0. Periods that are multiples
/// of each other fall together.
pub fn set(window: HWND, timer: usize, period: u32) {
    BEAT.with_borrow_mut(|beat| {
        let (window, period) = (window.0 as isize, period as u64);
        if beat.parts.iter().any(|part| (part.window, part.timer, part.period) == (window, timer, period)) {
            return;
        }
        beat.parts.retain(|part| (part.window, part.timer) != (window, timer));
        if let Some(last) = (beat.now() + EARLY).checked_div(period) {
            beat.parts.push(Part { window, timer, period, last });
        }
        beat.wind_up();
    });
}

impl Beat {
    fn now(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    /// Sets the one real timer to the next moment at which something is due.
    fn wind_up(&mut self) {
        let now = self.now();
        let next = self.parts.iter().map(|part| ((part.last + 1) * part.period).saturating_sub(now).max(1)).min();
        unsafe {
            match next {
                Some(wait) => self.clock = SetTimer(None, self.clock, wait as u32, Some(on_time)),
                None if self.clock != 0 => {
                    let _ = KillTimer(None, std::mem::take(&mut self.clock));
                }
                None => (),
            }
        }
    }
}

/// Which parts are due, each once, also if some of its times were missed.
fn due(parts: &mut [Part], now: u64) -> Vec<Part> {
    parts
        .iter_mut()
        .filter_map(|part| {
            let count = (now + EARLY) / part.period;
            (count > std::mem::replace(&mut part.last, count)).then_some(*part)
        })
        .collect()
}

unsafe extern "system" fn on_time(_: HWND, _: u32, _: usize, _: u32) {
    let due = BEAT.with_borrow_mut(|beat| {
        let now = beat.now();
        let due = due(&mut beat.parts, now);
        beat.wind_up();
        due
    });
    for part in due {
        // An earlier one may have stopped it.
        if BEAT
            .with_borrow(|beat| beat.parts.iter().any(|other| (other.window, other.timer) == (part.window, part.timer)))
        {
            SendMessageW(HWND(part.window as _), WM_TIMER, WPARAM(part.timer), LPARAM(0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn falls_together_and_keeps_its_speed() {
        let mut parts = [80, 120, 160].map(|period| Part { window: 1, timer: period as usize, period, last: 0 });
        let mut counts = [0; 3];
        let mut moments = 0;
        for now in (0..=2400).step_by(16) {
            // As often as Windows' timers can come.
            let due = due(&mut parts, now);
            moments += !due.is_empty() as i32;
            for part in due {
                counts[[80, 120, 160].iter().position(|p| *p == part.period).unwrap()] += 1;
            }
        }
        assert_eq!((counts, moments), ([30, 20, 15], 40), "without one clock there would be 65 moments");
    }
}
