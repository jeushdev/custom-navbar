//! Checks whether one click-through window can show glass and everything else, with an empty window under it that takes the mouse.
//! Usage: overlay layered late. Without "late" the window shows before its content is ready, and its glass stays dull.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::{mem::size_of, thread};
use windows::core::*;
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Media::Control::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Color;
use windows::UI::Composition::*;

static RED: AtomicBool = AtomicBool::new(true);
static STARTED: AtomicU32 = AtomicU32::new(0);

fn last_input() -> u32 {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        let _ = GetLastInputInfo(&mut info);
    }
    info.dwTime
}

fn is_media_playing() -> Result<bool> {
    for session in GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?.GetSessions()? {
        if session.GetPlaybackInfo()?.PlaybackStatus()?
            == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
        {
            return Ok(true);
        }
    }
    Ok(false)
}

extern "system" fn on_message(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if message == WM_PAINT && GetWindowLongPtrW(hwnd, GWLP_USERDATA) != 0 {
            let mut info = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut info);
            let color = if GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 2 {
                0x404040
            } else if RED.load(Relaxed) {
                0x0000FF
            } else {
                0x00FF00
            };
            let brush = CreateSolidBrush(COLORREF(color));
            FillRect(dc, &info.rcPaint, brush);
            let _ = DeleteObject(brush);
            let _ = EndPaint(hwnd, &info);
            return LRESULT(0);
        }
        DefWindowProcW(hwnd, message, w, l)
    }
}

/// Lets Windows deliver messages for this long, and stops everything if someone uses the PC.
unsafe fn pump(ms: u32) {
    let end = GetTickCount() + ms;
    let mut message = MSG::default();
    loop {
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
        if last_input() != STARTED.load(Relaxed) {
            println!("stopped: someone used the mouse or keyboard");
            std::process::exit(4);
        }
        if GetTickCount() >= end {
            return;
        }
        MsgWaitForMultipleObjects(None, false, 5, QS_ALLINPUT);
    }
}

unsafe fn pixel(x: i32, y: i32) -> u32 {
    let screen = GetDC(None);
    let color = GetPixel(screen, x, y).0;
    ReleaseDC(None, screen);
    color
}

fn main() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let queue = CreateDispatcherQueueController(DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        })?;
        STARTED.store(last_input(), Relaxed);
        let idle = GetTickCount().wrapping_sub(last_input()) / 1000;
        let playing = thread::spawn(|| is_media_playing().unwrap_or(true)).join().unwrap();
        println!("music     reading what is playing works from Rust");
        if idle < 60 || playing {
            println!("not started: the PC is in use (idle {idle} s) or something is playing");
            std::process::exit(3);
        }
        let mut screen = RECT::default();
        unsafe extern "system" fn find(_: HMONITOR, _: HDC, place: *mut RECT, found: LPARAM) -> BOOL {
            if (*place).left != 0 || (*place).top != 0 {
                *(found.0 as *mut RECT) = *place;
            }
            true.into()
        }
        let _ = EnumDisplayMonitors(None, None, Some(find), LPARAM(&mut screen as *mut _ as _));
        let module = GetModuleHandleW(None)?;
        let class = w!("DockTrialHard");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: module.into(),
            lpszClassName: class,
            ..Default::default()
        });
        let quiet = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let make = |style: WINDOW_EX_STYLE, x: i32, y: i32, w: i32, h: i32, kind: isize| -> Result<HWND> {
            let window = CreateWindowExW(
                style,
                class,
                w!("Dock trial hard parts"),
                WS_POPUP,
                screen.left + x,
                screen.top + y,
                w,
                h,
                None,
                None,
                module,
                None,
            )?;
            SetWindowLongPtrW(window, GWLP_USERDATA, kind);
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            Ok(window)
        };
        let (width, height) = (screen.right - screen.left, screen.bottom - screen.top);
        let _backdrop = make(quiet, 0, 1, width, height - 1, 2)?;
        // One click-through window holds everything that is seen, and an empty one under the dock takes the mouse.
        let source = make(quiet, 300, 300, 120, 240, 1)?;
        let through = match std::env::args().nth(1).as_deref() {
            Some("plain") => WS_EX_NOREDIRECTIONBITMAP,
            Some("transparent") => WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT,
            _ => WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT,
        };
        let overlay = make(quiet | through, 0, 1, width, height - 1, 0)?;
        let _ = ShowWindow(overlay, SW_HIDE); // Glass is switched on before the window shows.
        let _ = SetLayeredWindowAttributes(overlay, COLORREF(0), 255, LWA_ALPHA);
        let yes = BOOL(1);
        DwmSetWindowAttribute(overlay, DWMWA_USE_HOSTBACKDROPBRUSH, &yes as *const _ as _, 4)?;
        let input = make(quiet | WS_EX_NOREDIRECTIONBITMAP, 200, 350, 100, 100, 0)?;
        let compositor = Compositor::new()?;
        let target = compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(overlay, false)?;
        let glass = compositor.CreateSpriteVisual()?;
        glass.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
        glass.SetOffset(Vector3 { X: 200.0, Y: 349.0, Z: 0.0 })?;
        glass.SetSize(Vector2 { X: 300.0, Y: 100.0 })?;
        target.SetRoot(&glass)?;
        let late = std::env::args().nth(2).is_some();
        if late {
            pump(300);
        }
        let _ = ShowWindow(overlay, SW_SHOWNOACTIVATE);
        SetWindowPos(input, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE)?;
        pump(1500);
        let row: Vec<String> = [150, 220, 260, 290, 310, 320, 350, 400, 480, 550]
            .iter()
            .map(|x| format!("{:06x}", pixel(screen.left + x, screen.top + 400)))
            .collect();
        println!(
            "glass     pixels from left to right, a red strip lies at 300 to 420, the glass from 200 to 500: {row:?}"
        );
        println!("strip     itself, above the glass: {:06x}", pixel(screen.left + 350, screen.top + 320));
        let at = |x: i32| WindowFromPoint(POINT { x: screen.left + x, y: screen.top + 400 });
        println!(
            "mouse     dock's own part reaches the input window: {}, the rest goes through to the window below: {}",
            at(250) == input,
            at(320) == source
        );
        drop((queue, target));
        std::process::exit(0);
    }
}
