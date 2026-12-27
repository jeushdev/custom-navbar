//! Checks the parts of the dock that are hard to get right, with windows of its own on the second screen:
//! a live preview on glass, whether it moves together with its frame, click-through, staying on top, and the keyboard hook.
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Mutex;
use std::{collections::BTreeMap, mem::size_of, thread, time::Duration};
use windows::core::*;
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Media::Control::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::*;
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
static WATCH: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicU32 = AtomicU32::new(0);
static APART: Mutex<Vec<i32>> = Mutex::new(vec![]);
const INSET: i32 = 10;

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

/// Reads one row over our own window in every frame shown, and notes how far the preview is from its frame's left edge.
unsafe fn watch(screen: RECT, row: i32) -> Result<()> {
    let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
    let adapter = factory.EnumAdapters1(0)?;
    let output = (0..)
        .map_while(|i| adapter.EnumOutputs(i).ok())
        .find(|o| o.GetDesc().is_ok_and(|d| d.DesktopCoordinates == screen))
        .ok_or(Error::from(E_FAIL))?;
    let (mut device, mut context) = (None, None);
    D3D11CreateDevice(
        &adapter.cast::<IDXGIAdapter>()?,
        D3D_DRIVER_TYPE_UNKNOWN,
        None,
        D3D11_CREATE_DEVICE_FLAG(0),
        None,
        D3D11_SDK_VERSION,
        Some(&mut device),
        None,
        Some(&mut context),
    )?;
    let (device, context) = (device.unwrap(), context.unwrap());
    let duplication = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
    loop {
        let (mut info, mut resource) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
        if duplication.AcquireNextFrame(50, &mut info, &mut resource).is_err() {
            continue;
        }
        if info.LastPresentTime != 0 && WATCH.load(Relaxed) {
            let texture: ID3D11Texture2D = resource.unwrap().cast()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut desc);
            let small = D3D11_TEXTURE2D_DESC {
                Height: 1,
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
                MipLevels: 1,
                ArraySize: 1,
                ..desc
            };
            let mut copy = None;
            device.CreateTexture2D(&small, None, Some(&mut copy))?;
            let copy = copy.unwrap();
            let y = (row - screen.top) as u32;
            context.CopySubresourceRegion(
                &copy,
                0,
                0,
                0,
                0,
                &texture,
                0,
                Some(&D3D11_BOX { left: 0, right: desc.Width, top: y, bottom: y + 1, front: 0, back: 1 }),
            );
            let mut data = D3D11_MAPPED_SUBRESOURCE::default();
            context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut data))?;
            let pixels = std::slice::from_raw_parts(data.pData as *const u32, desc.Width as usize);
            let is = |r: u32, g: u32, b: u32| {
                move |p: &u32| {
                    (p >> 16 & 255).abs_diff(r) < 60 && (p >> 8 & 255).abs_diff(g) < 60 && (p & 255).abs_diff(b) < 60
                }
            };
            let (frame, preview) = (pixels.iter().position(is(0, 0, 255)), pixels.iter().position(is(0, 255, 0)));
            if let (Some(f), Some(p)) = (frame, preview) {
                APART.lock().unwrap().push(p as i32 - f as i32 - INSET);
            }
            context.Unmap(&copy, 0);
        }
        duplication.ReleaseFrame()?;
    }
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
        let source = make(quiet, 100, 560, 400, 240, 1)?; // The "app" whose preview is shown.
        let panel = make(quiet | WS_EX_NOREDIRECTIONBITMAP, 100, 100, width - 200, 300, 0)?;
        let yes = BOOL(1);
        DwmSetWindowAttribute(panel, DWMWA_USE_HOSTBACKDROPBRUSH, &yes as *const _ as _, 4)?;
        let compositor = Compositor::new()?;
        let target = compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(panel, false)?;
        let root = compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let glass = compositor.CreateSpriteVisual()?;
        glass.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
        glass.SetSize(Vector2 { X: (width - 200) as f32, Y: 300.0 })?;
        root.Children()?.InsertAtTop(&glass)?;
        let frame = compositor.CreateSpriteVisual()?;
        frame.SetBrush(&compositor.CreateColorBrushWithColor(Color { A: 255, R: 0, G: 0, B: 255 })?)?;
        frame.SetSize(Vector2 { X: 220.0, Y: 140.0 })?;
        root.Children()?.InsertAtTop(&frame)?;
        let thumbnail = DwmRegisterThumbnail(panel, source)?;
        let place = |x: i32| -> Result<()> {
            frame.SetOffset(Vector3 { X: x as f32, Y: 80.0, Z: 0.0 })?;
            DwmUpdateThumbnailProperties(
                thumbnail,
                &DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE,
                    fVisible: true.into(),
                    rcDestination: RECT { left: x + INSET, top: 90, right: x + INSET + 200, bottom: 210 },
                    ..Default::default()
                },
            )
        };
        place(20)?;
        pump(400);
        let preview = (screen.left + 100 + 130, screen.top + 100 + 150);
        let first = pixel(preview.0, preview.1);
        RED.store(false, Relaxed);
        let _ = InvalidateRect(source, None, false);
        pump(200);
        let second = pixel(preview.0, preview.1);
        println!(
            "preview   {} (was {first:06x}, then {second:06x})",
            if first == 0x0000FF && second == 0x00FF00 { "shows the window live, on glass" } else { "FAILED" }
        );

        thread::spawn(move || {
            if let Err(e) = watch(screen, screen.top + 250) {
                println!("watching the frames failed: {e}")
            }
        });
        pump(500);
        WATCH.store(true, Relaxed);
        for step in 0..120 {
            let x = 20 + (step as f64 / 119.0 * std::f64::consts::PI).sin().mul_add(900.0, 0.0) as i32;
            place(x)?;
            pump(0);
            DwmFlush()?;
        }
        pump(200);
        WATCH.store(false, Relaxed);
        let mut counts = BTreeMap::new();
        for apart in APART.lock().unwrap().iter() {
            *counts.entry(*apart).or_insert(0) += 1;
        }
        println!("moving    pixels between preview and frame, and in how many frames: {counts:?}");

        let through =
            make(quiet | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT, 100, 560, 400, 240, 0)?;
        SetLayeredWindowAttributes(through, COLORREF(0), 255, LWA_ALPHA)?;
        pump(100);
        let hit = WindowFromPoint(POINT { x: screen.left + 200, y: screen.top + 660 });
        println!("clicks    {}", if hit == source { "go through the scenery to the window below" } else { "FAILED" });
        SetWindowPos(source, HWND_NOTOPMOST, screen.left + 100, screen.top + 150, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE)?;
        SetWindowPos(source, HWND_TOP, 0, 0, 0, 0, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE)?;
        pump(100);
        println!(
            "on top    {}",
            if WindowFromPoint(POINT { x: screen.left + 300, y: screen.top + 200 }) == panel {
                "stays above a window brought to the front"
            } else {
                "FAILED"
            }
        );

        unsafe extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
            CallNextHookEx(None, code, w, l)
        }
        let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), module, 0);
        println!(
            "keys      {}",
            if hook.is_ok() { "can be watched for Alt+Tab and the Windows key" } else { "FAILED" }
        );
        if let Ok(hook) = hook {
            UnhookWindowsHookEx(hook)?;
        }
        DwmUnregisterThumbnail(thumbnail)?;
        drop((queue, target));
        std::process::exit(0);
    }
}
