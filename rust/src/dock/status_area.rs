//! How the dock runs the status bar and its panel: when they show, and what a click on them does.
use super::*;
use crate::beat;
use crate::devices;
use crate::languages;
use crate::quick_settings::{self, QuickSettings, Radios};
use crate::settings::BarSpot;
use crate::status_bar::{self, Press, Reading, StatusBar};
use crate::status_panel::{self, Deed, List, StatusPanel};

const STEP: u32 = 160;
const VOLUME_STEP: f64 = 0.02;

/// Everything is made when it is first needed, and the bar is given up again when the person switches it off.
#[derive(Default)]
pub struct StatusArea {
    pub bar: Option<StatusBar>,
    pub panel: Option<StatusPanel>,
    quick: Option<QuickSettings>,
    previous: Window, // Gets the keyboard back when the panel closes.
    is_moving: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BarChange {
    Show(bool),
    Big(bool),
    Spot(BarSpot),
}

pub unsafe fn register_classes() -> Result<()> {
    let module = GetModuleHandleW(None)?;
    for class in [status_bar::CLASS, status_panel::CLASS] {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: module.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
    }
    Ok(())
}

impl StatusArea {
    pub fn panel_is_open(&self) -> bool {
        self.panel.as_ref().is_some_and(StatusPanel::is_open)
    }
}

impl Dock {
    /// Shows the latest readings on the bar and the panel. Returns whether the dock may have to make room.
    pub(super) fn update_bar(&mut self) -> Result<bool> {
        if !self.settings.show_status_bar {
            self.dismiss_status_panel(false);
            self.status.panel = None;
            self.keep_bar_moving();
            return Ok(self.status.bar.take().is_some());
        }
        let facts = self.latest.for_bar();
        if facts.time.is_empty() {
            return Ok(false); // Nothing is known yet.
        }
        let theme = self.theme();
        let bar = match &mut self.status.bar {
            Some(bar) => bar,
            none => none.insert(StatusBar::new(self.view.graphics())?),
        };
        let moved = bar.show(&facts, &self.settings, theme, self.area, self.screen_scale)?;
        if let Some(panel) = &mut self.status.panel {
            panel.show(&facts)?;
        }
        if !bar.card.is_shown {
            self.look_at_bar()?;
        }
        Ok(moved)
    }

    /// Follows a change of the settings, the edge or the screen. The dock has to be drawn and placed again afterwards.
    pub(super) fn arrange_bar(&mut self) -> Result<()> {
        self.dismiss_status_panel(false);
        self.update_bar()?;
        self.look_at_bar()
    }

    /// Checks for full screen, for apps behind the bar, and for the buttons of a window in its corner.
    pub(super) fn look_at_bar(&mut self) -> Result<()> {
        let shown = !self.hiding.in_full_screen;
        if !shown {
            self.dismiss_status_panel(false);
        }
        let pretended = self.test.as_ref().map(|test| test.situation & Test::COVERED != 0);
        let covered = |place| pretended.unwrap_or_else(|| is_covered(place));
        let Some(bar) = &mut self.status.bar else { return Ok(()) };
        let mut moved = false;
        if shown {
            let beside_buttons = bar.buttons_corner().is_some_and(covered);
            moved = bar.step_aside(beside_buttons)?;
            bar.is_calm = covered(bar.card.place);
            bar.card.show()?;
        } else {
            bar.card.hide();
        }
        if let Some(flyouts) = &self.flyouts {
            flyouts.set_bar(self.bar_home());
        }
        self.keep_bar_moving();
        if moved && self.has_content() {
            self.draw_dock()?;
            self.put_in_place(None)?;
        }
        Ok(())
    }

    fn keep_bar_moving(&mut self) {
        let bar_moves = self.status.bar.as_ref().is_some_and(|bar| bar.card.is_shown && !bar.is_calm);
        let moves = (bar_moves || self.status.panel_is_open()) && animates();
        if moves != std::mem::replace(&mut self.status.is_moving, moves) {
            beat::set(self.input, STATUS_TIMER, if moves { STEP } else { 0 });
        }
    }

    pub(super) fn step_bar(&mut self) -> Result<()> {
        if let Some(bar) = self.status.bar.as_mut().filter(|bar| bar.card.is_shown && !bar.is_calm) {
            bar.step()?; // Nothing moves in front of an app.
        }
        self.status.panel.as_mut().map_or(Ok(()), StatusPanel::step)
    }

    /// How much of the dock's edge the bar takes, in pixels.
    pub(super) fn taken_by_bar(&self) -> i32 {
        let Some(bar) = &self.status.bar else { return 0 };
        let (place, area) = (bar.card.place, self.area);
        match (self.settings.edge, StatusBar::spot(&self.settings)) {
            (DockEdge::Bottom, BarSpot::BottomRight) | (DockEdge::Top, BarSpot::TopRight) => area.2 - place.left,
            (DockEdge::Right, BarSpot::BottomRight) => area.3 - place.top,
            (DockEdge::Right, BarSpot::TopRight) => place.bottom - area.1,
            _ => 0,
        }
    }

    /// Moves the dock over if it would touch the bar. Places are in the dock's area.
    pub(super) fn beside_bar(&self, (left, top): (i32, i32), (width, height): (i32, i32)) -> (i32, i32) {
        let Some(bar) = &self.status.bar else { return (left, top) };
        let (area, bar) = (self.area, bar.card.place);
        let bar = RECT {
            left: bar.left - area.0,
            top: bar.top - area.1,
            right: bar.right - area.0,
            bottom: bar.bottom - area.1,
        };
        make_room(
            (left, top),
            (width, height),
            bar,
            area.3 - area.1,
            is_upright(self.settings.edge),
            (GAP_TO_EDGE * self.scale).round() as i32,
        )
    }

    pub(super) fn bar_entries(&self) -> Vec<Entry<Action>> {
        let settings = &self.settings;
        let entry = |name, checked, change| Entry::checked(name, checked, Action::StatusBar(change));
        let spot = |name, spot| entry(name, settings.status_bar_spot == spot, BarChange::Spot(spot));
        vec![
            entry("Small", !settings.big_status_bar, BarChange::Big(false)),
            entry("Big", settings.big_status_bar, BarChange::Big(true)),
            Entry::Line,
            spot("Bottom right", BarSpot::BottomRight),
            spot("Top right", BarSpot::TopRight),
            spot("Top middle", BarSpot::TopMiddle),
            Entry::Line,
            entry("Show the status bar", settings.show_status_bar, BarChange::Show(!settings.show_status_bar)),
        ]
    }

    pub(super) fn change_bar(&mut self, change: BarChange) -> Result<()> {
        match change {
            BarChange::Show(show) => self.settings.show_status_bar = show,
            BarChange::Big(big) => self.settings.big_status_bar = big,
            BarChange::Spot(spot) => self.settings.status_bar_spot = spot,
        }
        self.save();
        self.arrange_bar()?;
        self.facts = self.latest.for_dock(self.settings.show_status_bar, clock(is_upright(self.settings.edge))); // What the bar doesn't show.
        self.draw_dock()?;
        self.put_in_place(None)
    }

    pub(super) fn handle_bar(&mut self, message: u32, w: WPARAM, l: LPARAM) -> Option<(Result<()>, Option<Menu>)> {
        let (x, y) = ((l.0 & 0xFFFF) as i16 as i32, (l.0 >> 16) as i16 as i32);
        let bar = self.status.bar.as_ref()?;
        let place = bar.card.place;
        let done = match message {
            WM_MOUSEMOVE if bar.press.is_some() => self.drag_bar(),
            WM_MOUSEMOVE => {
                let over = bar.item_at(x, y);
                self.watch_for_leaving(bar.card.window);
                self.hover(over.map(Hovered::Bar))
            }
            WM_MOUSELEAVE => self.hover(None),
            WM_LBUTTONDOWN => {
                self.press_bar(x, y);
                Ok(())
            }
            WM_CAPTURECHANGED => {
                self.let_go_of_bar();
                Ok(())
            }
            readable::USE => {
                let reading = bar.reading(w.0);
                self.open_reading(reading)
            }
            WM_LBUTTONUP => {
                let released = bar.item_at(x, y);
                let pressed = self.let_go_of_bar().filter(|i| Some(*i) == released);
                if self.test.is_none() {
                    let _ = unsafe { ReleaseCapture() };
                }
                let reading = pressed.and_then(|i| self.status.bar.as_ref()?.reading(i));
                self.open_reading(reading)
            }
            WM_MOUSEWHEEL => {
                let on_volume =
                    bar.item_at(x - place.left, y - place.top).and_then(|i| bar.reading(i)) == Some(Reading::Volume);
                match self.latest.volume.filter(|_| on_volume) {
                    Some(volume) => {
                        let steps = (w.0 >> 16) as i16 as f64 / WHEEL_DELTA as f64;
                        self.ask_quick(quick_settings::Ask::Volume((volume + steps * VOLUME_STEP).clamp(0.0, 1.0)))
                    }
                    None => Ok(()),
                }
            }
            WM_RBUTTONUP => {
                self.dismiss_status_panel(false);
                let done = self.hover(None);
                let (x, y) = self.mouse();
                return Some((done, self.bar_menu(RECT { left: x, top: y, right: x, bottom: y }, self.bar_entries())));
            }
            WM_CLOSE => Ok(()),
            _ => return None,
        };
        Some((done, None))
    }

    fn press_bar(&mut self, x: i32, y: i32) {
        let (at, is_test) = (self.mouse(), self.test.is_some());
        self.tip.hide();
        let Some(bar) = &mut self.status.bar else { return };
        bar.press = Some(Press { at, item: bar.item_at(x, y), drags: false });
        if !is_test {
            unsafe { SetCapture(bar.card.window) }; // Else a fast mouse would leave the bar unnoticed.
        }
    }

    /// Pulls the bar along, and gives it another of its places when the mouse comes near that one.
    fn drag_bar(&mut self) -> Result<()> {
        let (mouse, scale, edge) = (self.mouse(), self.screen_scale as f64, self.settings.edge);
        let Some(bar) = &mut self.status.bar else { return Ok(()) };
        let Some(press) = &mut bar.press else { return Ok(()) };
        if !press.drags {
            let from = if press.item.is_some() { DRAG_FROM_BUTTON } else { DRAG_FROM };
            if distance(mouse, press.at) < from * scale {
                return Ok(());
            }
            press.drags = true;
            bar.hold_from(mouse);
            self.keep_moving();
            self.hover(None)?;
            self.dismiss_status_panel(false);
        }
        let near = self.status.bar.as_ref().and_then(|bar| bar.spot_near(mouse, SIDE_ZONE * scale, edge));
        let Some(spot) = near else { return Ok(()) };
        self.act(Action::StatusBar(BarChange::Spot(spot)))?;
        if let Some(bar) = &mut self.status.bar {
            bar.hold_from(mouse);
        }
        Ok(())
    }

    /// Returns what was pressed, if the bar wasn't dragged.
    pub(super) fn let_go_of_bar(&mut self) -> Option<usize> {
        self.status.bar.as_mut()?.let_go()
    }

    fn open_reading(&mut self, reading: Option<Reading>) -> Result<()> {
        match reading {
            None => Ok(()),
            Some(Reading::Time) => self.act(Action::Flyout(Flyout::Notifications)),
            Some(_) => self.act(Action::StatusPanel),
        }
    }

    /// Unlike the dock's own menus, this one does not bring up the dock.
    fn bar_menu(&mut self, place: RECT, entries: Vec<Entry<Action>>) -> Option<Menu> {
        let owner = self.status.bar.as_ref()?.card.window;
        let chosen_by_test = self.test.as_mut().map(|test| test.menu_choice.take());
        Some(Menu { place, edge: self.bar_edge(), owner, entries, chosen_by_test })
    }

    fn bar_edge(&self) -> DockEdge {
        if StatusBar::spot(&self.settings) == BarSpot::BottomRight {
            DockEdge::Bottom
        } else {
            DockEdge::Top
        }
    }

    /// Where the pop-ups of Windows go, or None while the bar doesn't show.
    pub(super) fn bar_home(&self) -> Option<Home> {
        let card = self.status.bar.as_ref().map(|bar| &bar.card).filter(|card| card.is_shown)?;
        Some(Home {
            edge: self.bar_edge(),
            part: card.place,
            clear: card.place,
            area: rect(self.area),
            scale: self.screen_scale,
        })
    }

    fn list_entries(&self, list: List) -> Vec<Entry<Action>> {
        match list {
            List::Devices => device_entries(),
            List::Languages => {
                let window = self.status.previous;
                let current = languages::of(window);
                languages::all()
                    .into_iter()
                    .map(|language| {
                        Entry::checked(
                            &language.name,
                            language.number == current,
                            Action::Language(window, language.number),
                        )
                    })
                    .collect()
            }
        }
    }

    // The panel.

    pub(super) fn toggle_status_panel(&mut self) -> Result<()> {
        if self.status.panel_is_open() {
            self.dismiss_status_panel(true);
            return Ok(());
        }
        let Some(bar) = self.status.bar.as_ref().map(|bar| bar.card.place) else { return Ok(()) };
        self.hover(None)?;
        self.dismiss_panel(false);
        self.tray_list.hide();
        self.status.previous = self.front();
        let theme = self.theme();
        let panel = match &mut self.status.panel {
            Some(panel) => panel,
            none => none.insert(StatusPanel::new(self.view.graphics())?),
        };
        panel.open(
            &self.latest.for_bar(),
            quick_settings::brightness(),
            &self.settings,
            theme,
            StatusBar::spot(&self.settings),
            bar,
            rect(self.area),
            self.screen_scale,
        )?;
        if self.test.is_some() {
            panel.show_radios(Radios { wifi: Some(true), bluetooth: Some(false) })?;
        } else {
            input::take_focus(panel.card.window);
            self.had_focus = Window::foreground().process() == std::process::id();
            self.ask_quick(quick_settings::Ask::Look)?;
        }
        self.keep_bar_moving();
        Ok(())
    }

    pub(super) fn dismiss_status_panel(&mut self, restore_focus: bool) {
        let Some(panel) = self.status.panel.as_mut().filter(|panel| panel.is_open()) else { return };
        if restore_focus && self.test.is_none() {
            let _ = unsafe { SetForegroundWindow(self.status.previous.handle()) };
        }
        panel.dismiss();
        self.keep_bar_moving();
    }

    pub(super) fn read_radios(&mut self) -> Result<()> {
        match (self.status.quick.as_ref().and_then(QuickSettings::latest), &mut self.status.panel) {
            (Some(radios), Some(panel)) => panel.show_radios(radios),
            _ => Ok(()),
        }
    }

    fn ask_quick(&mut self, ask: quick_settings::Ask) -> Result<()> {
        if let Some(test) = &self.test {
            test.log(&format!("{ask:?}"));
            if let (quick_settings::Ask::WiFi(on), Some(panel)) = (ask, &mut self.status.panel) {
                panel.show_radios(Radios { wifi: Some(on), bluetooth: Some(false) })?;
            }
        } else {
            let tell = Window(self.input.0 as isize);
            self.status.quick.get_or_insert_with(|| QuickSettings::start(tell, RADIO_NEWS)).ask(ask);
        }
        if let quick_settings::Ask::Volume(volume) = ask {
            self.latest.volume = Some(volume);
            self.update_bar()?;
        }
        Ok(())
    }

    pub(super) fn handle_status_panel(
        &mut self,
        message: u32,
        w: WPARAM,
        l: LPARAM,
    ) -> Option<(Result<()>, Option<Menu>)> {
        let (x, y) = ((l.0 & 0xFFFF) as i16 as i32, (l.0 >> 16) as i16 as i32);
        let is_test = self.test.is_some();
        let panel = self.status.panel.as_mut().filter(|panel| panel.is_open())?;
        let (window, place) = (panel.card.window, panel.card.place);
        let deed = match message {
            WM_KEYDOWN => panel.key(VIRTUAL_KEY(w.0 as u16), unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0),
            WM_MOUSEMOVE => {
                let deed = panel.mouse_moved(x, y);
                self.watch_for_leaving(window);
                deed
            }
            WM_MOUSELEAVE => panel.hover(None).map(|_| None),
            WM_LBUTTONDOWN => {
                if !is_test {
                    unsafe { SetCapture(window) }; // A slider goes on outside of the panel.
                }
                panel.press(x, y)
            }
            WM_LBUTTONUP => {
                let deed = panel.release(x, y);
                if !is_test {
                    let _ = unsafe { ReleaseCapture() };
                }
                Ok(deed)
            }
            readable::USE => panel.use_thing(w.0, l.0),
            WM_CAPTURECHANGED => {
                panel.let_go();
                Ok(None)
            }
            WM_MOUSEWHEEL => panel.wheel(x - place.left, y - place.top, (w.0 >> 16) as i16 as f64 / WHEEL_DELTA as f64),
            WM_ACTIVATE if w.0 as u32 & 0xFFFF == WA_INACTIVE => {
                self.dismiss_status_panel(false);
                Ok(None)
            }
            WM_CLOSE => Ok(Some(Deed::Dismiss)),
            _ => return None,
        };
        if let Ok(Some(Deed::Choose(list))) = deed {
            self.dismiss_status_panel(false);
            let place = self.status.bar.as_ref()?.card.place;
            return Some((Ok(()), self.bar_menu(place, self.list_entries(list))));
        }
        let done = deed.and_then(|deed| match deed {
            None | Some(Deed::Choose(_)) => Ok(()),
            Some(Deed::Ask(ask)) => self.ask_quick(ask),
            Some(Deed::Dismiss) => {
                self.dismiss_status_panel(true);
                Ok(())
            }
            Some(Deed::Open(flyout)) => {
                self.dismiss_status_panel(false);
                self.act(Action::Flyout(flyout))
            }
            Some(Deed::OpenPage(page)) => {
                self.dismiss_status_panel(false);
                match &self.test {
                    Some(test) => test.log(&format!("Page({page})")),
                    None => quick_settings::open_page(page),
                }
                Ok(())
            }
        });
        Some((done, None))
    }

    /// For tests: whether the bar shows, is calm and has its panel open, and how many readings it has.
    pub(super) fn bar_state(&self) -> isize {
        let Some(bar) = &self.status.bar else { return 0 };
        bar.card.is_shown as isize
            | (bar.is_calm as isize) << 1
            | (self.status.panel_is_open() as isize) << 2
            | (self.status.is_moving as isize) << 3
            | (bar.count() as isize) << 8
    }
}

/// Those to eject come first.
pub(super) fn device_entries() -> Vec<Entry<Action>> {
    let mut entries: Vec<_> = devices::connected()
        .into_iter()
        .map(|device| match device.ejects {
            Some(number) => Entry::new(format!("Eject {}", device.name), Action::Eject(number)),
            None => Entry::new(device.name, Action::Run(Target::Page("connecteddevices".into()))),
        })
        .collect();
    if entries.is_empty() {
        entries.push(Entry::new("No USB devices connected", Action::Run(Target::Page("connecteddevices".into()))));
    }
    entries
}

/// Where a dock of this size goes so that it keeps this gap to the bar.
fn make_room(
    (left, top): (i32, i32),
    (width, height): (i32, i32),
    bar: RECT,
    area_height: i32,
    upright: bool,
    gap: i32,
) -> (i32, i32) {
    let is_clear = bar.left - gap >= left + width
        || bar.right + gap <= left
        || bar.top - gap >= top + height
        || bar.bottom + gap <= top;
    if is_clear {
        (left, top)
    } else if !upright {
        ((bar.left - gap - width).max(gap), top)
    } else if bar.top > area_height / 2 {
        (left, (bar.top - gap - height).max(gap))
    } else {
        (left, bar.bottom + gap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dock_makes_room_for_the_bar() {
        let bar = RECT { left: 1672, top: 1165, right: 1912, bottom: 1192 };
        let bottom = |left, width| make_room((left, 1148), (width, 44), bar, 1200, false, 8);
        assert_eq!(bottom(600, 700), (600, 1148));
        assert_eq!(bottom(210, 1500), (164, 1148));
        let right = |top, height| make_room((1868, top), (44, height), bar, 1200, true, 8);
        assert_eq!(right(400, 400), (1868, 400));
        assert_eq!(right(100, 1080), (1868, 77));
        let at_top = RECT { top: 8, bottom: 35, ..bar };
        assert_eq!(make_room((1868, 20), (44, 1100), at_top, 1200, true, 8), (1868, 43));
    }
}
