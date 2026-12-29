//! When the dock shows and hides, and how it slides there.
use super::*;

/// Whether what opened still has the attention of the person.
#[derive(Default)]
pub(super) struct Focus {
    had_it: bool,
    front: Window, // When it opened.
}

impl Focus {
    pub(super) fn of_what_opened() -> Self {
        Focus { had_it: false, front: Window::foreground() }
    }

    /// It is over once another program comes to the front. If Windows never gave the dock the focus, the keyboard doesn't
    /// reach it, and it has to notice by itself that the person left.
    fn is_over(&mut self, front: Window, own: u32, left: bool) -> bool {
        self.is_over_for((front, front.process()), own, left)
    }

    fn is_over_for(&mut self, (front, process): (Window, u32), own: u32, left: bool) -> bool {
        self.had_it |= process == own;
        process != 0 && process != own && (self.had_it || front != self.front || left)
    }
}

impl Dock {
    pub(super) fn look_around(&mut self) -> Result<()> {
        self.looks += 1;
        if self.looks % 10 == 0 && self.settings.hide_taskbar && self.settings.taskbar_state_before.is_some() {
            self.taskbar.keep_hidden();
        }
        // Windows tells about this too, but not while the dock itself is what brings another window up.
        let acted = self.test.is_none() && self.input_watch.has_acted(self.mouse(), rect(self.screen));
        if self.test.is_none() && (self.panel.is_open || self.tray_list.is_open || self.status.panel_is_open()) {
            let elsewhere = self.input_watch.has_clicked && !self.is_over_own_window();
            if self.focus.is_over(Window::foreground(), std::process::id(), elsewhere || input::is_escape_down()) {
                self.dismiss_panel(false);
                self.dismiss_status_panel(false);
                self.tray_list.hide();
            }
        }
        self.keys_allowed
            .update(self.settings.windows_key_opens_panel, self.settings.alt_tab_opens_switcher && !self.full_screen);
        if !self.has_content() {
            return Ok(());
        }
        let (mouse, screen, place) = (self.mouse(), rect(self.screen), self.place());
        let menu_open = self.menu_open
            || self.is_dragging
            || self.tray_list.is_open
            || self.panel.is_open
            || self.customize.is_open
            || self.maker.is_open();
        let common = Situation {
            edge: self.settings.edge,
            place,
            screen,
            mouse,
            menu_open,
            acted: false,
            app_in_front: None,
            full_screen: false,
            covered: false,
        };
        let now = match &mut self.test {
            Some(test) => test.situation(common),
            None => {
                let front = Window::foreground();
                let app_in_front = if front.is_desktop() {
                    Some(false)
                } else if front.is_app() {
                    Some(true)
                } else {
                    None
                };
                Situation { acted, app_in_front, full_screen: self.full_screen, covered: is_covered(place), ..common }
            }
        };
        let change = self.hiding.update(&now);
        if self.looks % 3 == 0
            || self.hiding.in_full_screen == self.status.bar.as_ref().is_some_and(|bar| bar.card.is_shown)
        {
            self.look_at_bar()?;
        }
        if self.hiding.is_shown {
            let calm = if self.test.is_some() { now.covered } else { is_covered(self.scenery_place()) };
            self.scenery.set_calm(calm)?;
        }
        if let Some(show) = change {
            self.scenery.set_moving(false);
            if show && self.is_away {
                self.scenery.regrow()?;
            }
            if show {
                self.set_away(false)?;
            } else {
                self.hover(None)?;
                self.tray_list.hide();
            }
            self.motion.slide(show);
            self.keep_moving();
        }
        Ok(())
    }

    fn is_over_own_window(&self) -> bool {
        let (x, y) = self.mouse();
        let window = Window(unsafe { WindowFromPoint(POINT { x, y }) }.0 as isize);
        window.process() == std::process::id()
    }

    pub(super) fn set_away(&mut self, away: bool) -> Result<()> {
        self.is_away = away;
        self.scenery.visual.SetIsVisible(!self.scenery_away && !self.panel_shows())?;
        for window in [self.seen, self.input] {
            let _ = unsafe { ShowWindow(window, if away { SW_HIDE } else { SW_SHOWNOACTIVATE }) };
        }
        Ok(())
    }

    pub(super) fn keep_moving(&mut self) {
        if self.frames.start() {
            self.last_frame = Instant::now();
        }
    }

    pub(super) fn step_motion(&mut self) -> Result<()> {
        self.frames.waiting.store(false, Ordering::Release);
        if !self.frames.running.load(Ordering::Acquire) {
            return Ok(());
        }
        let now = Instant::now();
        let seconds = (now - self.last_frame).as_secs_f64().min(0.05);
        self.last_frame = now;
        if !animates() {
            self.motion.finish();
        }
        let (x, y) = self.mouse();
        self.view.move_by(self.motion.step(seconds, (x as f64, y as f64)))?;
        let mut panel_moves = self.panel.motion.is_moving();
        if panel_moves {
            panel_moves = self.panel.step(seconds)?;
            if !panel_moves {
                self.settle_panel()?;
            }
        }
        let switcher_moves = self.switcher.step(seconds)?;
        let bar = self.status.bar.as_mut();
        let bar_moves = bar.map_or(Ok(false), |bar| bar.step_motion(seconds, (x, y), animates()))?;
        if self.motion.is_moving() || panel_moves || switcher_moves || bar_moves {
            return Ok(());
        }
        self.frames.running.store(false, Ordering::Release);
        self.settle()
    }

    /// Everything that waited for the dock to stand still.
    fn settle(&mut self) -> Result<()> {
        if self.place_after_motion {
            self.put_in_place(None)?;
        }
        if !self.hiding.is_shown {
            self.set_away(true)?;
            self.scenery.grow_from(1.0)?; // Ready to come up over an app, where nothing should move.
        } else {
            if std::mem::take(&mut self.scenery_away) {
                self.hiding.linger_longer(); // To see it grow, which it does here even over an app.
                self.scenery.visual.SetIsVisible(!self.panel_shows())?;
            }
            self.scenery.set_moving(!self.panel_shows());
        }
        self.update_facts()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_opened_is_over_when_the_person_leaves_it() {
        const OWN: u32 = 1;
        let (panel, app, other, none) = ((Window(1), OWN), (Window(2), 2), (Window(3), 3), (Window(0), 0));
        let opened_over = |front: (Window, u32)| Focus { had_it: false, front: front.0 };

        // It got the focus.
        let mut focus = opened_over(panel);
        assert!(!focus.is_over_for(panel, OWN, true), "a click outside takes the focus away first");
        assert!(!focus.is_over_for(none, OWN, false), "nothing is in front for a moment");
        assert!(focus.is_over_for(app, OWN, false));
        // Something else came before the dock looked for the first time.
        assert!(opened_over(panel).is_over_for(app, OWN, false));

        // Windows left the focus with the app.
        let mut focus = opened_over(app);
        assert!(!focus.is_over_for(app, OWN, false), "it stays open");
        assert!(focus.is_over_for(app, OWN, true), "Esc, or a click outside");
        assert!(focus.is_over_for(other, OWN, false));
        // It gets the focus later, by a click into it.
        assert!(!focus.is_over_for(panel, OWN, false));
        assert!(focus.is_over_for(app, OWN, false));
    }
}
