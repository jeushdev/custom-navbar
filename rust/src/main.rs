//! The dock. While it is being built it only shows itself: it does not touch the Windows taskbar, the tray or any setting.
//! For tests: --area left,top,right,bottom  --edge 0 to 3  --scene 0 to 2
#![windows_subsystem = "windows"]
use dockcraft::apps::{Apps, StartMenu};
use dockcraft::graphics::Graphics;
use dockcraft::layout::is_upright;
use dockcraft::scene::{DockEdge, SceneKind};
use dockcraft::settings::{self, Settings};
use dockcraft::view::{corner_in, Facts, View};
use dockcraft::windows_list::Window;
use dockcraft::{status, usage};
use std::cell::RefCell;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use std::thread;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

const FACTS_READY: u32 = WM_APP + 1;
const SCENE_TIMER: usize = 1;
const GROW_TIME: f64 = 1.8;
const GROW_STEP: u32 = 33;
const PARTICLE_STEP: u32 = 80;

struct Dock {
    view: View,
    seen: HWND,
    input: HWND,
    area: (i32, i32, i32, i32),
    scale: f32,
    edge: DockEdge,
    scene: SceneKind,
    facts: Receiver<Facts>,
    shown: Option<Facts>,
    growth: f64,
    last_step: Instant,
    last_particle_step: Instant,
    is_visible: bool,
    _target: DesktopWindowTarget,
}

thread_local!(static DOCK: RefCell<Option<Dock>> = const { RefCell::new(None) });

fn main() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let settings = Settings::load(&settings::folder().join("settings.json"));
        let dock = open(settings)?;
        SetTimer(dock.input, SCENE_TIMER, GROW_STEP, None);
        DOCK.with(|d| *d.borrow_mut() = Some(dock));
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).into() {
            DispatchMessageW(&message);
        }
        DOCK.with(|d| d.borrow_mut().take());
    }
    Ok(())
}

fn option(name: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != name).nth(1)
}

fn choice<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_str(&option(name)?).ok()
}

/// The main screen without a visible Windows taskbar.
unsafe fn free_area() -> Result<(i32, i32, i32, i32)> {
    let mut area = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as _), Default::default())?;
    Ok((area.left, area.top, area.right, area.bottom))
}

unsafe fn open(settings: Settings) -> Result<Dock> {
    let test_area = option("--area").and_then(|text| {
        let sides: Vec<i32> = text.split(',').filter_map(|side| side.parse().ok()).collect();
        <[i32; 4]>::try_from(sides).ok().map(|[left, top, right, bottom]| (left, top, right, bottom))
    });
    let area = match test_area { Some(area) => area, None => free_area()? };
    let (edge, scene) = (choice("--edge").unwrap_or(settings.edge), choice("--scene").unwrap_or(settings.scene));
    let (mut dpi, mut dpi_y) = (96, 96);
    GetDpiForMonitor(MonitorFromPoint(POINT { x: area.0, y: area.1 }, MONITOR_DEFAULTTOPRIMARY), MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y)?;
    let scale = dpi as f32 / 96.0;

    let module = GetModuleHandleW(None)?;
    let class = w!("Dockcraft");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: module.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
    let quiet = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let input = CreateWindowExW(quiet, class, w!("Dockcraft"), WS_POPUP, 0, 0, 0, 0, None, None, module, None)?;
    let (width, height) = (area.2 - area.0, area.3 - area.1);
    let seen = CreateWindowExW(quiet | WS_EX_LAYERED | WS_EX_TRANSPARENT, class, w!("Dockcraft picture"), WS_POPUP, area.0, area.1, width, height, input, None, module, None)?;
    SetLayeredWindowAttributes(seen, COLORREF(0), 255, LWA_ALPHA)?;
    let yes = BOOL(1);
    DwmSetWindowAttribute(seen, DWMWA_USE_HOSTBACKDROPBRUSH, &yes as *const _ as _, 4)?;
    let view = View::new(Graphics::new()?, scale)?;
    let target = view.compositor().cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(seen, false)?;
    target.SetRoot(&view.root)?;
    let facts = watch_facts(settings.pinned, is_upright(edge), input);
    let now = Instant::now();
    Ok(Dock { view, seen, input, area, scale, edge, scene, facts, shown: None, growth: 0.0, last_step: now, last_particle_step: now, is_visible: false, _target: target })
}

/// Reads everything the dock shows once a second on a thread of its own, because other programs can be slow to answer.
fn watch_facts(pinned: Vec<String>, upright: bool, tell: HWND) -> Receiver<Facts> {
    let (send, receive) = channel();
    let tell = Window(tell.0 as isize);
    thread::spawn(move || {
        if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
            return;
        }
        let usage_file = settings::folder().join("claude-usage.json");
        let mut apps = Apps::default();
        if let Ok(menu) = StartMenu::load() {
            apps.set_start_menu(menu);
        }
        let media = status::Media::new().ok();
        loop {
            let usage = usage::read(&usage_file).map(|usage| (usage.used_percent, time_left(usage.resets_at - usage::now())));
            let facts = Facts {
                apps: apps.list(&pinned, Window::foreground()),
                track: media.as_ref().and_then(|media| media.track()),
                usage,
                network: status::network(),
                battery: status::battery(),
                time: clock(if upright { w!("h:mm") } else { PCWSTR::null() }, true),
                date: clock(if upright { w!("d MMM") } else { w!("ddd d MMM") }, false),
            };
            if send.send(facts).is_err() {
                return; // The dock has closed.
            }
            let _ = unsafe { PostMessageW(tell.handle(), FACTS_READY, None, None) };
            thread::sleep(Duration::from_secs(1));
        }
    });
    receive
}

fn time_left(seconds: i64) -> String {
    let minutes = seconds / 60;
    if minutes >= 60 { format!("{}h {}m", minutes / 60, minutes % 60) } else { format!("{minutes}m") }
}

/// The time or date now, the way the person's own Windows writes it.
fn clock(format: PCWSTR, is_time: bool) -> String {
    let mut text = [0u16; 64];
    let length = unsafe {
        if is_time {
            GetTimeFormatEx(None, TIME_NOSECONDS, None, format, Some(&mut text))
        } else {
            GetDateFormatEx(None, ENUM_DATE_FORMATS_FLAGS(0), None, format, Some(&mut text), None)
        }
    };
    String::from_utf16_lossy(&text[..(length as usize).saturating_sub(1)])
}

impl Dock {
    fn show_facts(&mut self) -> Result<()> {
        let Some(facts) = self.facts.try_iter().last() else { return Ok(()) };
        if self.shown.as_ref() == Some(&facts) {
            return Ok(());
        }
        let before = self.view.size();
        self.view.show(&facts, self.edge)?;
        self.shown = Some(facts);
        let size = self.view.size();
        if size != before {
            let (x, y) = corner_in(self.area, self.edge, size, self.scale);
            self.view.place(x, y, self.scene, self.edge)?;
            self.view.draw_scene(self.growth, true, false)?;
            unsafe { SetWindowPos(self.input, HWND_TOPMOST, self.area.0 + x, self.area.1 + y, size.0, size.1, SWP_NOACTIVATE)? };
        }
        Ok(())
    }

    fn step(&mut self) -> Result<()> {
        if !self.is_visible {
            if self.view.size().0 == 0 {
                return Ok(());
            }
            // Only now that its content is there. Shown any earlier, its glass would stay dull.
            for window in [self.seen, self.input] {
                let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
            }
            (self.is_visible, self.last_step) = (true, Instant::now());
        }
        let now = Instant::now();
        let was_growing = self.growth < 1.0;
        self.growth = (self.growth + (now - self.last_step).as_secs_f64() / GROW_TIME).clamp(0.1, 1.0);
        self.last_step = now;
        let moves = now - self.last_particle_step >= Duration::from_millis(PARTICLE_STEP as u64 * 9 / 10);
        if moves {
            self.last_particle_step = now;
        }
        self.view.draw_scene(self.growth, true, moves)?;
        if was_growing && self.growth >= 1.0 {
            unsafe { SetTimer(self.input, SCENE_TIMER, PARTICLE_STEP, None) };
        }
        Ok(())
    }
}

extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let done = DOCK.with(|cell| {
        let mut cell = cell.try_borrow_mut().ok()?;
        let dock = cell.as_mut()?;
        match message {
            WM_TIMER => Some(dock.step()),
            FACTS_READY => Some(dock.show_facts()),
            WM_MOUSEMOVE => {
                let (x, y) = ((l.0 & 0xFFFF) as i16, (l.0 >> 16) as i16);
                Some(dock.view.hover(dock.view.part_at(x as f32, y as f32)))
            }
            _ => None,
        }
    });
    match done {
        Some(result) => {
            result.expect("the dock could not draw");
            LRESULT(0)
        }
        None if message == WM_CLOSE => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        None => unsafe { DefWindowProcW(window, message, w, l) },
    }
}
