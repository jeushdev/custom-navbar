//! What screen readers find on the dock, and which of its windows has the keyboard.
use super::*;
use crate::readable::{Role, Thing};
use crate::status_panel::StatusPanel;

/// What is in one of the dock's windows.
pub(super) fn things_in(window: HWND) -> Option<Vec<Thing>> {
    DOCK.with(|cell| cell.try_borrow().ok()?.as_ref()?.things_in(window))
}

/// After a message that can have moved the keyboard to something else.
pub(super) fn follow_focus(window: HWND, message: u32, w: WPARAM) {
    let can_move = matches!(
        message,
        WM_KEYDOWN | WM_CHAR | WM_SETFOCUS | PANEL_NEWS | START_KEY | SWITCH_STEP | readable::USE | Test::MESSAGE
    ) || (message == WM_TIMER && w.0 == REVEAL_TIMER);
    if can_move {
        let at = DOCK.with(|cell| Some(cell.try_borrow().ok()?.as_ref()?.keyboard_window(window)));
        readable::follow_focus(at.unwrap_or(window), things_in);
    }
}

impl Dock {
    /// News for the keyboard's window can come to the dock's own window.
    fn keyboard_window(&self, window: HWND) -> HWND {
        if self.switcher.is_shown() {
            self.switcher.window
        } else if self.panel.is_open {
            self.panel.window
        } else {
            window
        }
    }

    fn things_in(&self, window: HWND) -> Option<Vec<Thing>> {
        if window == self.input {
            return Some(self.things());
        }
        if window == self.tray_list.window {
            return Some((0..self.tray_icons.len()).filter_map(|i| self.thing(i, Hovered::TrayIcon(i))).collect());
        }
        if window == self.panel.window {
            return self.panel.is_open.then(|| self.panel.things());
        }
        if window == self.customize.window() {
            return self.customize.is_open.then(|| self.customize.things());
        }
        if window == self.maker.window() {
            return self.maker.is_open().then(|| self.maker.things());
        }
        if window == self.switcher.window {
            return self.switcher.is_shown().then(|| self.switcher.things());
        }
        if let Some(bar) = self.status.bar.as_ref().filter(|bar| bar.card.window == window) {
            return Some((0..bar.count()).filter_map(|i| self.thing(i, Hovered::Bar(i))).collect());
        }
        self.status
            .panel
            .as_ref()
            .filter(|panel| panel.card.window == window && panel.is_open())
            .map(StatusPanel::things)
    }

    /// A button that is called what its tooltip says.
    fn thing(&self, id: usize, over: Hovered) -> Option<Thing> {
        Some(Thing::new(id, self.tip_text(over)?, Role::Button, self.hovered_place(over)?))
    }

    /// Everything on the dock, with the buttons for music after the title.
    fn parts(&self) -> Vec<Part> {
        let places = self.view.layout.places.iter().map(|(part, _)| *part);
        places
            .flat_map(|part| match part {
                Part::Music => vec![part, Part::Previous, Part::PlayPause, Part::Next],
                _ => vec![part],
            })
            .filter(|part| *part != Part::Line && self.view.place_of(*part).is_some())
            .collect()
    }

    fn things(&self) -> Vec<Thing> {
        let is_playing = self.facts.track.as_ref().is_some_and(|track| track.is_playing);
        let all = self.parts().into_iter().enumerate().filter_map(|(id, part)| {
            let mut thing = self.thing(id, Hovered::Part(part))?;
            match part {
                Part::App(i) => match self.facts.apps.get(i)?.windows.len() {
                    0 => (),
                    1 => thing.name += ", open",
                    count => thing.name += &format!(", {count} windows"),
                },
                Part::PlayPause => thing.name = if is_playing { "Pause" } else { "Play" }.into(),
                Part::Music | Part::Usage => thing.role = Role::Text,
                _ => (),
            }
            Some(thing)
        });
        all.collect()
    }

    /// Acts like a click on it.
    pub(super) fn use_part(&mut self, id: usize) -> (Result<()>, Option<Menu>) {
        match self.parts().get(id) {
            Some(part) => self.click(*part),
            None => (Ok(()), None),
        }
    }
}
