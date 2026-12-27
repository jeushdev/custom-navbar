//! Windows' own pop-ups, such as the list of Wi-Fi networks and the notifications. Windows opens them in the corner of
//! its taskbar, so they are moved to the status bar or the dock as soon as they show.
use crate::popup::keep_on;
use crate::scene::DockEdge;
use crate::search;
use crate::windows_list::Window;
use std::cell::Cell;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{w, Result, PCWSTR, VARIANT};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::DWMWA_CLOAKED;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flyout {
    QuickSettings,
    WiFi,
    Bluetooth,
    Sound,
    Cast,
    Notifications,
}

impl Flyout {
    fn address(self) -> &'static str {
        match self {
            // Without a page it can open the notifications instead. One that Windows doesn't know opens the first page.
            Flyout::QuickSettings => "ms-actioncenter:controlcenter/first",
            Flyout::WiFi => "ms-availablenetworks:",
            Flyout::Bluetooth => "ms-actioncenter:controlcenter/bluetooth",
            Flyout::Sound => "ms-actioncenter:controlcenter/volume",
            Flyout::Cast => "ms-actioncenter:controlcenter/cast",
            Flyout::Notifications => "ms-actioncenter:",
        }
    }
}

/// What the pop-ups come from: the status bar, or the dock with the clicked part of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Home {
    /// They open away from this side of the screen.
    pub edge: DockEdge,
    pub part: RECT,
    /// All that they must not cover.
    pub clear: RECT,
    pub area: RECT,
    pub scale: f32,
}

const GAP: f32 = 10.0;
const GAP_TO_EDGE: f32 = 8.0;
/// Around the pop-up, its window has an empty margin.
const MARGIN: f32 = 12.0;
const LOOK: u32 = WM_APP + 1;
/// Its height changes with the page it shows, so it is measured again for as long as it is open.
const FOLLOW_STEP: u32 = 100;
const OPENING_STEP: u32 = 15;
const TIME_TO_OPEN: Duration = Duration::from_secs(2);
/// The click that asks for a pop-up has just closed it, if it was open.
const SAME_CLICK: Duration = Duration::from_millis(400);

#[derive(Default)]
struct Shared {
    bar: Option<Home>,
    asked: Option<(Flyout, Home, Instant)>,
    to_open: Option<Flyout>,
    /// The latest one that showed, and until when.
    seen: Option<(Window, bool, Instant)>,
    /// The notifications stay where they are put, even when the dock is gone.
    notifications: Option<Window>,
}

pub struct Flyouts {
    shared: Arc<Mutex<Shared>>,
    thread: u32,
}

thread_local!(static THREAD: Cell<u32> = const { Cell::new(0) });

impl Flyouts {
    pub fn start() -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (send, started) = std::sync::mpsc::channel();
        let theirs = shared.clone();
        thread::spawn(move || {
            let id = unsafe { GetCurrentThreadId() };
            THREAD.set(id);
            let _ = unsafe { PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE) }; // From here on it can get messages.
            let _ = send.send(id);
            let _ = Mover::run(theirs); // Without it, the pop-ups stay where Windows puts them.
        });
        Flyouts { shared, thread: started.recv().unwrap_or(0) }
    }

    /// Where the status bar is, or None while it doesn't show.
    pub fn set_bar(&self, bar: Option<Home>) {
        self.shared.lock().unwrap().bar = bar;
    }

    /// Opens it at this place, or closes it if it is open.
    pub fn toggle(&self, flyout: Flyout, home: Home) {
        let mut shared = self.shared.lock().unwrap();
        let is_notifications = flyout == Flyout::Notifications;
        if let Some((window, _, _)) =
            shared.seen.take_if(|(_, kind, until)| *kind == is_notifications && until.elapsed() < SAME_CLICK)
        {
            return window.close();
        }
        shared.asked = Some((flyout, home, Instant::now()));
        shared.to_open = Some(flyout);
        drop(shared);
        let _ = unsafe { PostThreadMessageW(self.thread, LOOK, None, None) };
    }
}

impl Drop for Flyouts {
    fn drop(&mut self) {
        if let Some(window) = self.shared.lock().unwrap().notifications.take() {
            // Back to the corner beside the taskbar.
            let (mut area, place) = (RECT::default(), place_of(window));
            let _ = unsafe {
                SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as _), Default::default())
            };
            let _ = unsafe {
                SetWindowPos(
                    window.handle(),
                    None,
                    area.right - (place.right - place.left),
                    area.bottom - (place.bottom - place.top),
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
            };
        }
    }
}

/// What it is found by in the window, and its parts that can be seen.
enum Kind {
    Flyout { is_notifications: bool, parts: Vec<IUIAutomationElement> },
    Toast,
}

struct Mover {
    shared: Arc<Mutex<Shared>>,
    automation: Option<IUIAutomation>,
    open: Option<(Window, Kind)>,
    height: Option<i32>,
    timer: usize,
    opening_until: Instant,
    heard_process: u32,
}

impl Mover {
    fn run(shared: Arc<Mutex<Shared>>) -> Result<()> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            for event in [EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_UNCLOAKED] {
                SetWinEventHook(event, event, None, Some(on_event), 0, 0, WINEVENT_OUTOFCONTEXT);
            }
            let mut mover = Mover {
                shared,
                automation: None,
                open: None,
                height: None,
                timer: 0,
                opening_until: Instant::now(),
                heard_process: 0,
            };
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                match message.message {
                    LOOK => {
                        mover.opening_until = Instant::now() + TIME_TO_OPEN;
                        let to_open = mover.shared.lock().unwrap().to_open.take();
                        if let Some(flyout) = to_open {
                            search::open(flyout.address());
                        }
                        mover.look();
                    }
                    WM_TIMER => mover.look(),
                    _ => {
                        DispatchMessageW(&message);
                    }
                }
            }
        }
        Ok(())
    }

    fn look(&mut self) {
        let shown = shown();
        if self.open.as_ref().is_some_and(|(window, _)| !shown.contains(window)) {
            (self.open, self.height) = (None, None);
            let mut shared = self.shared.lock().unwrap();
            shared.asked = shared.asked.filter(|(_, _, since)| since.elapsed() < TIME_TO_OPEN);
            // The next one may be on its way.
        }
        for window in &shown {
            if !self.open.as_ref().is_some_and(|(known, kind)| known == window && matches!(kind, Kind::Flyout { .. })) {
                let kind = self.kind_of(*window);
                self.listen_to(*window);
                match kind {
                    Kind::Toast => self.keep_toast_off_bar(*window),
                    kind => self.open = Some((*window, kind)),
                }
            }
        }
        self.follow();
        let step = match &self.open {
            _ if Instant::now() < self.opening_until => OPENING_STEP,
            Some(_) => FOLLOW_STEP,
            None => 0,
        };
        unsafe {
            if step > 0 {
                self.timer = SetTimer(None, self.timer, step, None);
            } else if self.timer != 0 {
                let _ = KillTimer(None, std::mem::take(&mut self.timer));
            }
        }
    }

    /// Quick settings don't always come to the front, so their program says when it shows a window.
    fn listen_to(&mut self, window: Window) {
        let process = window.process();
        if window.class() == QUICK_SETTINGS && process != std::mem::replace(&mut self.heard_process, process) {
            unsafe {
                SetWinEventHook(
                    EVENT_OBJECT_SHOW,
                    EVENT_OBJECT_SHOW,
                    None,
                    Some(on_event),
                    process,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
        }
    }

    fn kind_of(&mut self, window: Window) -> Kind {
        if self.automation.is_none() {
            self.automation = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL) }.ok();
            // Only now, because it takes memory.
        }
        let find = |id: &str| unsafe {
            let automation = self.automation.as_ref()?;
            let named = automation.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(id)).ok()?;
            automation.ElementFromHandle(window.handle()).ok()?.FindFirst(TreeScope_Descendants, &named).ok()
        };
        if window.class() == QUICK_SETTINGS {
            return Kind::Flyout { is_notifications: false, parts: find("ControlCenterRegion").into_iter().collect() };
        }
        let parts: Vec<_> = ["NotificationCenterGrid", "CalendarCenterGrid"].into_iter().filter_map(find).collect();
        if parts.is_empty() {
            Kind::Toast
        } else {
            Kind::Flyout { is_notifications: true, parts }
        }
    }

    fn follow(&mut self) {
        let Some((window, Kind::Flyout { is_notifications, parts })) = &self.open else { return };
        let home = {
            let mut shared = self.shared.lock().unwrap();
            shared.seen = Some((*window, *is_notifications, Instant::now()));
            if *is_notifications {
                shared.notifications = Some(*window);
            }
            let asked = shared.asked.filter(|(flyout, _, _)| (*flyout == Flyout::Notifications) == *is_notifications);
            asked.map(|(_, home, _)| home).or(shared.bar)
        };
        let Some(home) = home else { return };
        let whole = place_of(*window);
        let mut visible = without_margin(whole, home.scale);
        // The content lies at the bottom of its window. It slides in, so only its height says something.
        let places = parts
            .iter()
            .filter_map(|part| unsafe { part.CurrentBoundingRectangle() }.ok())
            .filter(|place| place.bottom > place.top);
        let height = places
            .map(|place| (place.top, place.bottom))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
            .map(|(top, bottom)| bottom - top);
        let Some(height) = height else { return };
        let before = self.height.replace(height);
        if before.is_some_and(|before| before != height) {
            return; // It is still changing.
        }
        visible.top = visible.top.max(visible.bottom - height);
        move_by(*window, whole, visible, place_at(home, (visible.right - visible.left, visible.bottom - visible.top)));
    }

    /// A new notification stays in the corner that Windows gives it, unless it would cover the status bar.
    fn keep_toast_off_bar(&self, window: Window) {
        let Some(bar) = self.shared.lock().unwrap().bar else { return };
        let whole = place_of(window);
        let visible = without_margin(whole, bar.scale);
        if touches(visible, bar.clear) {
            let place = place_at(bar, (visible.right - visible.left, visible.bottom - visible.top));
            move_by(window, whole, visible, place);
        }
    }
}

const QUICK_SETTINGS: &str = "ControlCenterWindow";
const NOTIFICATIONS: &str = "Windows.UI.Core.CoreWindow";

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, _: u32, window: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 && [QUICK_SETTINGS, NOTIFICATIONS].contains(&Window(window.0 as isize).class().as_str())
    {
        let _ = PostThreadMessageW(THREAD.get(), LOOK, None, None);
    }
}

/// The pop-ups of the taskbar on the screen. They are in a layer that the usual lists of windows leave out.
fn shown() -> Vec<Window> {
    let mut found = vec![];
    for class in [w!("ControlCenterWindow"), w!("Windows.UI.Core.CoreWindow")] {
        let mut last = HWND::default();
        while let Ok(next) = unsafe { FindWindowExW(None, last, class, PCWSTR::null()) } {
            last = next;
            let window = Window(next.0 as isize);
            let is_shown =
                unsafe { IsWindowVisible(next) }.as_bool() && window.attribute::<u32>(DWMWA_CLOAKED) == Some(0);
            let of_taskbar = || {
                window.class() == QUICK_SETTINGS
                    || window.process_path().is_some_and(|path| path.ends_with("ShellExperienceHost.exe"))
            };
            if is_shown && of_taskbar() {
                found.push(window);
            }
        }
    }
    found
}

fn place_of(window: Window) -> RECT {
    let mut place = RECT::default();
    let _ = unsafe { GetWindowRect(window.handle(), &mut place) };
    place
}

fn without_margin(whole: RECT, scale: f32) -> RECT {
    let margin = (MARGIN * scale).round() as i32;
    RECT {
        left: whole.left + margin,
        top: whole.top + margin,
        right: whole.right - margin,
        bottom: whole.bottom - margin,
    }
}

fn move_by(window: Window, whole: RECT, visible: RECT, to: RECT) {
    let (x, y) = (to.left - visible.left, to.top - visible.top);
    if (x, y) != (0, 0) {
        let _ = unsafe {
            SetWindowPos(
                window.handle(),
                None,
                whole.left + x,
                whole.top + y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            )
        };
    }
}

fn touches(a: RECT, b: RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// Where a pop-up of this size goes. One that is too high for the room above or below goes beside its home.
fn place_at(home: Home, (width, height): (i32, i32)) -> RECT {
    let Home { edge, part, clear, area, scale } = home;
    let (gap, inset) = ((GAP * scale).round() as i32, (GAP_TO_EDGE * scale).round() as i32);
    let area =
        RECT { left: area.left + inset, top: area.top + inset, right: area.right - inset, bottom: area.bottom - inset };
    let (x, y) = ((part.left + part.right - width) / 2, (part.top + part.bottom - height) / 2);
    let (above, below) = (clear.top - gap - height, clear.bottom + gap);
    let (before, after) = (clear.left - gap - width, clear.right + gap);
    let beside = if before >= area.left { before } else { after };
    let (left, top) = match edge {
        DockEdge::Bottom if above >= area.top => (x, above),
        DockEdge::Top if below + height <= area.bottom => (x, below),
        DockEdge::Bottom => (beside, area.bottom),
        DockEdge::Top => (beside, area.top),
        DockEdge::Left => (after, y),
        DockEdge::Right => (before, y),
    };
    keep_on(area, RECT { left, top, right: left + width, bottom: top + height })
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1200 };

    fn home(edge: DockEdge, part: RECT) -> Home {
        Home { edge, part, clear: part, area: AREA, scale: 1.0 }
    }

    fn corner(edge: DockEdge, part: RECT, size: (i32, i32)) -> (i32, i32) {
        let place = place_at(home(edge, part), size);
        assert!(!touches(place, part), "{place:?} covers {part:?}");
        (place.left, place.top)
    }

    #[test]
    fn comes_from_the_bar() {
        let bottom_right = RECT { left: 1672, top: 1165, right: 1912, bottom: 1192 };
        assert_eq!(corner(DockEdge::Bottom, bottom_right, (450, 500)), (1462, 655));
        let top_middle = RECT { left: 840, top: 8, right: 1080, bottom: 35 };
        assert_eq!(corner(DockEdge::Top, top_middle, (450, 500)), (735, 45));
    }

    #[test]
    fn goes_beside_the_bar_if_it_is_too_high() {
        let bottom_right = RECT { left: 1672, top: 1165, right: 1912, bottom: 1192 };
        assert_eq!(corner(DockEdge::Bottom, bottom_right, (420, 1175)), (1242, 17));
        let top_left = RECT { left: 8, top: 8, right: 248, bottom: 35 };
        assert_eq!(corner(DockEdge::Top, top_left, (420, 1175)), (258, 8));
    }

    #[test]
    fn comes_from_a_dock_at_any_side() {
        let at_left = RECT { left: 8, top: 1100, right: 52, bottom: 1140 };
        assert_eq!(corner(DockEdge::Left, at_left, (450, 500)), (62, 692));
        let at_right = RECT { left: 1868, top: 60, right: 1912, bottom: 100 };
        assert_eq!(corner(DockEdge::Right, at_right, (450, 500)), (1408, 8));
    }
}
