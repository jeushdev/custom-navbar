//! How the dock runs the Start panel: opening, closing, and what the person asks for in it.
use super::*;

impl Dock {
    /// It is open or still sliding away. Until then, the dock's own scenery stays out of its way.
    pub(super) fn panel_shows(&self) -> bool {
        self.panel.is_open || self.panel.motion.is_moving()
    }

    pub(super) fn toggle_panel(&mut self) -> Result<()> {
        if self.panel.is_open {
            self.dismiss_panel(true);
            return Ok(());
        }
        self.hover(None)?;
        self.dismiss_status_panel(false);
        self.tray_list.hide();
        self.panel.previous = self.front();
        let is_test_covered = self.test.as_ref().map(|test| test.situation & Test::COVERED != 0);
        let pins = self.settings.start_pinned.as_deref().unwrap_or_default();
        let (dock, area, theme) = (self.place(), rect(self.area), self.theme());
        self.panel.open(dock, self.settings.edge, &theme, area, self.screen_scale, pins, |place| {
            is_test_covered.unwrap_or_else(|| is_covered(place))
        })?;
        let (window, place) = (self.panel.window, self.panel.place());
        unsafe {
            SetWindowPos(
                window,
                HWND_TOPMOST,
                place.left,
                place.top,
                place.right - place.left,
                place.bottom - place.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?
        };
        if self.test.is_none() {
            input::take_focus(window);
            self.had_focus = Window::foreground().process() == std::process::id();
        }
        self.scenery.set_moving(false);
        self.scenery.visual.SetIsVisible(false)?;
        self.keep_moving();
        self.look_around() // The dock shows too.
    }

    pub(super) fn dismiss_panel(&mut self, restore_focus: bool) {
        if !self.panel.is_open {
            return;
        }
        if matches!(self.hovered, Some(Hovered::Panel(_))) {
            self.hovered = None;
            self.tip.hide();
        }
        if restore_focus && self.test.is_none() {
            let _ = unsafe { SetForegroundWindow(self.panel.previous.handle()) };
        }
        self.panel.dismiss();
        let _ = unsafe { ShowWindow(self.panel.window, SW_HIDE) };
        self.keep_moving();
    }

    pub(super) fn settle_panel(&mut self) -> Result<()> {
        if self.panel.is_open {
            self.panel.scenery.set_moving(true);
            return Ok(());
        }
        self.panel.put_away()?;
        self.scenery.visual.SetIsVisible(!self.scenery_away)?;
        self.scenery.regrow()?;
        self.scenery.set_moving(self.hiding.is_shown);
        Ok(())
    }

    pub(super) fn read_panel_news(&mut self) -> Result<()> {
        let pins = self.settings.start_pinned.as_deref().unwrap_or_default();
        if let Some(found) = self.panel.read_news(pins)? {
            if self.settings.start_pinned.is_none() {
                self.set_start_pins(if found.is_empty() { self.settings.pinned.clone() } else { found })?;
            }
        }
        Ok(())
    }

    pub(super) fn set_start_pins(&mut self, pins: Vec<String>) -> Result<()> {
        self.settings.start_pinned = Some(pins);
        self.save();
        self.panel.pins_changed(self.settings.start_pinned.as_deref().unwrap_or_default())
    }

    pub(super) fn handle_panel(&mut self, message: u32, w: WPARAM, l: LPARAM) -> Option<(Result<()>, Option<Menu>)> {
        if !self.panel.is_open {
            return None;
        }
        let (x, y) = ((l.0 & 0xFFFF) as i16 as f32, (l.0 >> 16) as i16 as f32);
        let pins = self.settings.start_pinned.as_deref().unwrap_or_default();
        let is_down = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0 as i32) } < 0;
        let wish = match message {
            WM_KEYDOWN => self.panel.key(VIRTUAL_KEY(w.0 as u16), is_down(VK_SHIFT), is_down(VK_CONTROL), pins),
            readable::USE => self.panel.use_thing(w.0),
            WM_CHAR => self.panel.letter(w.0 as u16, pins).map(|_| None),
            WM_MOUSEMOVE => {
                self.watch_for_leaving(self.panel.window);
                self.panel.mouse_moved(x, y).and_then(|over| self.hover(over.map(Hovered::Panel))).map(|_| None)
            }
            WM_MOUSELEAVE => self.panel.mouse_left().and_then(|_| self.hover(None)).map(|_| None),
            WM_SETCURSOR => {
                let mouse = self.mouse();
                let place = self.panel.place();
                let is_text = self.panel.is_on_text((mouse.0 - place.left) as f32, (mouse.1 - place.top) as f32);
                unsafe {
                    SetCursor(LoadCursorW(None, if is_text { IDC_IBEAM } else { IDC_ARROW }).unwrap_or_default())
                };
                Ok(None)
            }
            WM_MOUSEWHEEL => self.panel.wheel((w.0 >> 16) as i16 as f32 / WHEEL_DELTA as f32).map(|_| None),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                if self.test.is_none() {
                    unsafe { SetCapture(self.panel.window) };
                }
                self.panel.press(x, y, message == WM_LBUTTONDBLCLK).map(|_| None)
            }
            WM_LBUTTONUP => {
                let wish = self.panel.release(x, y);
                if self.test.is_none() {
                    let _ = unsafe { ReleaseCapture() };
                }
                Ok(wish)
            }
            WM_RBUTTONUP => {
                let entries = self.panel.right_click(x, y, pins, &self.settings.pinned);
                let mouse = self.mouse();
                let place = RECT { left: mouse.0, top: mouse.1, right: mouse.0, bottom: mouse.1 };
                return Some((
                    Ok(()),
                    entries.map(|entries| Menu {
                        edge: DockEdge::Top,
                        owner: self.panel.window,
                        ..self.menu(place, entries)
                    }),
                ));
            }
            WM_ACTIVATE if w.0 as u32 & 0xFFFF == WA_INACTIVE => {
                self.dismiss_panel(false);
                Ok(None)
            }
            WM_CLOSE => Ok(Some(Wish::Dismiss)),
            _ => return None,
        };
        Some(match wish {
            Err(problem) => (Err(problem), None),
            Ok(None) => (Ok(()), None),
            Ok(Some(Wish::Dismiss)) => {
                self.dismiss_panel(true);
                (Ok(()), None)
            }
            Ok(Some(Wish::Act(action))) => (self.act(action), None),
            Ok(Some(Wish::Menu(place, entries))) => {
                (Ok(()), Some(Menu { edge: DockEdge::Bottom, owner: self.panel.window, ..self.menu(place, entries) }))
            }
        })
    }
}
