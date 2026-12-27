//! Runs one test dock on the second screen, over a window of its own, and measures it.
//! It stops as soon as someone uses the mouse or keyboard. Usage: measure <picture.bmp> <program> [flags]
use dockcraft::testing::{open_samples, Driver, Test};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{mem::size_of, process::Command, thread};
use windows::core::*;
use windows::Media::Control::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Performance::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::*;

#[link(name = "ntdll")]
extern "system" {
    fn NtQuerySystemInformation(class: u32, buffer: *mut u8, size: u32, needed: *mut u32) -> i32;
}

const COMMAND: u32 = WM_APP + 1;
const REACH: i32 = 260; // How far above the screen's lower edge the watched column goes.

fn now() -> f64 {
    let (mut count, mut rate) = (0, 0);
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut rate);
    }
    count as f64 / rate as f64
}

fn last_input() -> u32 {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        let _ = GetLastInputInfo(&mut info);
    }
    info.dwTime
}

#[derive(Clone, Copy, Default, Debug)]
struct Usage {
    cycles: f64,
    cpu: f64,
    private_ws: f64,
    ws: f64,
    private: f64,
}

/// What Windows itself keeps for each program: processor seconds and megabytes.
fn usage(wanted: impl Fn(u32, &str) -> bool) -> Usage {
    unsafe {
        let mut buffer = vec![0u64; 1 << 18];
        let mut needed = 0;
        while NtQuerySystemInformation(5, buffer.as_mut_ptr() as _, (buffer.len() * 8) as u32, &mut needed) != 0 {
            buffer = vec![0u64; buffer.len() * 2];
        }
        let mut entry = buffer.as_ptr() as *const u8;
        let mut sum = Usage::default();
        loop {
            let read = |at: usize| (entry.add(at) as *const u64).read_unaligned();
            let length = (entry.add(56) as *const u16).read() as usize / 2;
            let name = if length == 0 {
                String::new()
            } else {
                String::from_utf16_lossy(std::slice::from_raw_parts(read(64) as *const u16, length))
            };
            if wanted(read(80) as u32, &name) {
                let mb = 1048576.0;
                sum.cycles += read(24) as f64;
                sum.cpu += (read(40) + read(48)) as f64 / 1e7;
                sum.private_ws += read(8) as f64 / mb;
                sum.ws += read(144) as f64 / mb;
                sum.private += read(200) as f64 / mb;
            }
            let next = (entry as *const u32).read();
            if next == 0 {
                return sum;
            }
            entry = entry.add(next as usize);
        }
    }
}

struct Counter {
    query: isize,
    counter: isize,
}

impl Counter {
    fn new(path: &str) -> Self {
        unsafe {
            let (mut query, mut counter) = (0isize, 0isize);
            PdhOpenQueryW(None, 0, &mut query);
            PdhAddEnglishCounterW(query, &HSTRING::from(path), 0, &mut counter);
            PdhCollectQueryData(query);
            Counter { query, counter }
        }
    }

    fn sum(&self) -> f64 {
        unsafe {
            PdhCollectQueryData(self.query);
            let (mut size, mut count) = (0, 0);
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            let mut items = vec![0u64; size as usize / 8 + 1];
            if PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                Some(items.as_mut_ptr() as _),
            ) != 0
            {
                return f64::NAN;
            }
            std::slice::from_raw_parts(items.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W, count as usize)
                .iter()
                .map(|i| i.FmtValue.Anonymous.doubleValue)
                .sum()
        }
    }
}

struct Frame {
    time: f64,
    top: i32,
}

/// Notes every frame Windows shows on that screen while on, and how high up the dock reaches in one column of pixels.
/// Only that column over our own window is read, and nothing is kept of it.
fn watch(screen: RECT, on: Arc<AtomicBool>, stop: Arc<AtomicBool>, frames: Arc<Mutex<Vec<Frame>>>) -> Result<()> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut found = None;
        for a in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(a) else { break };
            for o in 0.. {
                let Ok(output) = adapter.EnumOutputs(o) else { break };
                if output.GetDesc()?.DesktopCoordinates == screen {
                    found = Some((adapter.clone(), output));
                }
            }
        }
        let (adapter, output) = found.ok_or(Error::from(E_FAIL))?;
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
        let mut rate = 0;
        QueryPerformanceFrequency(&mut rate)?;
        let mut empty: Option<Vec<u32>> = None; // The column without a dock.
        while !stop.load(Relaxed) {
            if !on.load(Relaxed) {
                thread::sleep(Duration::from_millis(5));
                continue;
            }
            let duplication = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
            while on.load(Relaxed) {
                let (mut info, mut resource) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
                if duplication.AcquireNextFrame(50, &mut info, &mut resource).is_err() {
                    continue;
                }
                if info.LastPresentTime != 0 {
                    let texture: ID3D11Texture2D = resource.unwrap().cast()?;
                    let mut desc = D3D11_TEXTURE2D_DESC::default();
                    texture.GetDesc(&mut desc);
                    let (x, bottom) = (desc.Width / 2 - 60, desc.Height);
                    let small = D3D11_TEXTURE2D_DESC {
                        Width: 1,
                        Height: REACH as u32,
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
                    context.CopySubresourceRegion(
                        &copy,
                        0,
                        0,
                        0,
                        0,
                        &texture,
                        0,
                        Some(&D3D11_BOX {
                            left: x,
                            right: x + 1,
                            top: bottom - REACH as u32,
                            bottom,
                            front: 0,
                            back: 1,
                        }),
                    );
                    let mut data = D3D11_MAPPED_SUBRESOURCE::default();
                    context.Map(&copy, 0, D3D11_MAP_READ, 0, Some(&mut data))?;
                    let column: Vec<u32> = (0..REACH as usize)
                        .map(|y| *((data.pData as *const u8).add(y * data.RowPitch as usize) as *const u32))
                        .collect();
                    context.Unmap(&copy, 0);
                    let empty = empty.get_or_insert_with(|| column.clone());
                    let top = column.iter().zip(empty.iter()).position(|(a, b)| a != b).map_or(REACH, |y| y as i32);
                    frames.lock().unwrap().push(Frame { time: info.LastPresentTime as f64 / rate as f64, top });
                }
                duplication.ReleaseFrame()?;
            }
        }
    }
    Ok(())
}

extern "system" fn paint(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if message != WM_PAINT {
            return DefWindowProcW(hwnd, message, w, l);
        }
        let mut info = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut info);
        let colors = [0x5B8C3A, 0xC98A2D, 0x3C62C7, 0xE8DCC8, 0x7A4BA0, 0x2F9CB5];
        for y in 0..31 {
            for x in 0..49 {
                let brush = CreateSolidBrush(COLORREF(colors[((x * 5 + y * 7 + x * y) % 6) as usize]));
                FillRect(dc, &RECT { left: x * 40, top: y * 40, right: x * 40 + 40, bottom: y * 40 + 40 }, brush);
                let _ = DeleteObject(brush);
            }
        }
        let _ = EndPaint(hwnd, &info);
        LRESULT(0)
    }
}

#[link(name = "user32")]
extern "system" {
    fn GetWindowBand(window: HWND, band: *mut u32) -> BOOL;
}

/// Whether one of Windows' own flyouts is open there. They are above all usual windows, and not among them.
unsafe fn has_flyout(area: RECT) -> bool {
    let mut after = HWND::default();
    while let Ok(window) = FindWindowExW(None, after, None, None) {
        let (mut band, mut cloaked, mut place, mut both) = (0, 0u32, RECT::default(), RECT::default());
        let _ = GetWindowBand(window, &mut band);
        let _ = windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(
            window,
            windows::Win32::Graphics::Dwm::DWMWA_CLOAKED,
            &mut cloaked as *mut _ as _,
            4,
        );
        let _ = GetWindowRect(window, &mut place);
        if band > 1
            && cloaked == 0
            && IsWindowVisible(window).as_bool()
            && IntersectRect(&mut both, &place, &area).as_bool()
        {
            return true;
        }
        after = window;
    }
    false
}

/// Saves what is on the screen there, but only if every window above our own backdrop in that place is ours too.
unsafe fn picture(path: &str, backdrop: HWND, own: &[u32], area: RECT) -> bool {
    if has_flyout(area) {
        println!("a flyout of Windows is open");
        return false;
    }
    let mut window = GetTopWindow(None).unwrap_or_default();
    while window != backdrop && !window.is_invalid() {
        let (mut owner, mut place, mut both) = (0, RECT::default(), RECT::default());
        GetWindowThreadProcessId(window, Some(&mut owner));
        let _ = GetWindowRect(window, &mut place);
        if IsWindowVisible(window).as_bool()
            && !own.contains(&owner)
            && IntersectRect(&mut both, &place, &area).as_bool()
        {
            let mut cloaked = 0u32;
            let _ = windows::Win32::Graphics::Dwm::DwmGetWindowAttribute(
                window,
                windows::Win32::Graphics::Dwm::DWMWA_CLOAKED,
                &mut cloaked as *mut _ as _,
                4,
            );
            if cloaked == 0 {
                return false;
            }
        }
        window = GetWindow(window, GW_HWNDNEXT).unwrap_or_default();
    }
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let screen = GetDC(None);
    let memory = CreateCompatibleDC(screen);
    let bitmap = CreateCompatibleBitmap(screen, width, height);
    SelectObject(memory, bitmap);
    let _ = BitBlt(memory, 0, 0, width, height, screen, area.left, area.top, SRCCOPY);
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: 40,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    GetDIBits(memory, bitmap, 0, height as u32, Some(pixels.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
    let _ = (DeleteDC(memory), DeleteObject(bitmap), ReleaseDC(None, screen));
    let mut file = b"BM".to_vec();
    file.extend((54 + pixels.len() as u32).to_le_bytes());
    file.extend([0, 0, 0, 0, 54, 0, 0, 0]);
    file.extend(std::slice::from_raw_parts(&info.bmiHeader as *const _ as *const u8, 40));
    file.extend(pixels);
    std::fs::write(path, file).is_ok()
}

unsafe fn dock_window(process: u32) -> Option<HWND> {
    let mut window = FindWindowExW(None, None, None, w!("Dock trial")).unwrap_or_default();
    while !window.is_invalid() {
        let mut owner = 0;
        GetWindowThreadProcessId(window, Some(&mut owner));
        if owner == process && IsWindowVisible(window).as_bool() {
            return Some(window);
        }
        window = FindWindowExW(None, window, None, w!("Dock trial")).unwrap_or_default();
    }
    None
}

fn is_media_playing() -> Result<bool> {
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?;
    for session in manager.GetSessions()? {
        if session.GetPlaybackInfo()?.PlaybackStatus()?
            == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The cycles each thread of a program has used.
fn threads(id: u32) -> std::collections::HashMap<u32, u64> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Threading::{OpenThread, THREAD_QUERY_LIMITED_INFORMATION};
    #[link(name = "kernel32")]
    extern "system" {
        fn QueryThreadCycleTime(thread: *mut core::ffi::c_void, cycles: *mut u64) -> i32;
    }
    let mut found = std::collections::HashMap::new();
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).unwrap();
        let mut one = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
        let mut more = Thread32First(all, &mut one).is_ok();
        while more {
            if one.th32OwnerProcessID == id {
                if let Ok(thread) = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, one.th32ThreadID) {
                    let mut cycles = 0;
                    QueryThreadCycleTime(thread.0, &mut cycles);
                    found.insert(one.th32ThreadID, cycles);
                    let _ = windows::Win32::Foundation::CloseHandle(thread);
                }
            }
            more = Thread32Next(all, &mut one).is_ok();
        }
        let _ = windows::Win32::Foundation::CloseHandle(all);
    }
    found
}

/// Measures only the dock's own work and memory, beyond the left edge of all screens. That bothers nobody, so it can run at any time.
/// Usage: measure own <folder> <rounds> <program>... A program may start with settings for its surroundings: NAME=value;program
fn own(args: &[String]) {
    use dockcraft::widget_state::{Kind, Shown, State};
    let folder = std::path::Path::new(&args[0]).join("own");
    let rounds: usize = args[1].parse().expect("a number of rounds");
    let plain = r#"{"ShowStatusBar":false,"Look":{"NoScenery":true}}"#;
    let (start, ticks) = (now(), unsafe { std::arch::x86_64::_rdtsc() });
    for (what, settings, count) in [("still", plain, 0), ("snow, bar", "{}", 0), ("11 widgets", "{}", 11)] {
        for program in &args[2..] {
            let (setting, path) = program.split_once(';').unwrap_or(("", program));
            let mut seen = vec![];
            for _ in 0..rounds {
                let _ = std::fs::remove_dir_all(&folder);
                std::fs::create_dir_all(&folder).unwrap();
                std::fs::write(folder.join("settings.json"), settings).unwrap();
                let shown = Kind::ALL.into_iter().take(count).map(|kind| Shown { kind, spot: None }).collect();
                State { shown, note: "Water the plants.".into(), ..State::load(&folder.join("none.json")) }
                    .save(&folder.join("widgets.json"))
                    .unwrap();
                let mut dock = Command::new(path);
                if let Some((name, value)) = setting.split_once('=') {
                    dock.env(name, value);
                }
                let mut dock = dock
                    .args(["--area", "-6000,100,-4550,1300", "--edge", "0", "--scene", "0", "--settings"])
                    .arg(folder.join("settings.json"))
                    .spawn()
                    .expect("the dock did not start");
                let id = dock.id();
                let read = || (usage(|process, _| process == id), now(), threads(id));
                thread::sleep(Duration::from_secs(5));
                let before = read();
                thread::sleep(Duration::from_secs(std::env::var("LONG").map_or(8, |long| long.parse().unwrap())));
                let after = read();
                let (_, _) = (dock.kill(), dock.wait());
                let speed = (unsafe { std::arch::x86_64::_rdtsc() } - ticks) as f64 / (now() - start);
                let mut each: Vec<f64> = after
                    .2
                    .iter()
                    .map(|(thread, cycles)| {
                        (cycles - before.2.get(thread).unwrap_or(&0)) as f64 / (after.1 - before.1) / speed * 100.0
                    })
                    .filter(|share| *share > 0.01)
                    .collect();
                each.sort_by(|a, b| b.total_cmp(a));
                let each = each.iter().map(|share| format!("{share:.2}")).collect::<Vec<_>>().join(" ");
                seen.push((
                    (after.0.cycles - before.0.cycles) / (after.1 - before.1) / speed * 100.0,
                    after.0.private_ws,
                    after.0.private,
                    each,
                ));
            }
            seen.sort_by(|a, b| a.0.total_cmp(&b.0));
            let middle = &seen[seen.len() / 2];
            println!(
                "{what:11} {:5.2} %  {:5.1} MB in use, {:5.1} MB asked for   {setting} {}   threads: {}",
                middle.0,
                middle.1,
                middle.2,
                std::path::Path::new(path).file_stem().unwrap().to_string_lossy(),
                middle.3
            );
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args[0] == "own" {
        return own(&args[1..]);
    }
    const MODES: [&str; 10] =
        ["cost", "look", "widgets", "panel", "installer", "setup", "customize", "full", "switcher", "trial"];
    assert!(MODES.contains(&args[0].as_str()), "no such mode");
    // The background must never stay on the screen without anything to measure.
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |problem| {
        usual(problem);
        std::process::exit(1);
    }));
    thread::spawn(|| {
        thread::sleep(Duration::from_secs(600));
        println!("stopped: it took too long");
        std::process::exit(5);
    });
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let started = last_input();
        let idle = windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(started);
        if idle < 60_000 || is_media_playing().unwrap_or(true) {
            println!("not started: the PC is in use (idle {} s) or something is playing", idle / 1000);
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
        if screen.right == 0 {
            // Without a second screen it covers the main one, for as short as it takes.
            screen =
                RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) };
        }
        let module = GetModuleHandleW(None).unwrap();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(paint),
            hInstance: module.into(),
            lpszClassName: w!("DockTrialBackdrop"),
            ..Default::default()
        });
        // One pixel short of the full screen, so that Windows does not take it for a full screen app.
        let backdrop = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("DockTrialBackdrop"),
            w!("Dock trial backdrop"),
            WS_POPUP,
            screen.left,
            screen.top + 1,
            screen.right - screen.left,
            screen.bottom - screen.top - 1,
            None,
            None,
            module,
            None,
        )
        .unwrap();
        let _ = ShowWindow(backdrop, SW_SHOWNOACTIVATE);
        let back = backdrop.0 as isize;
        thread::spawn(move || {
            run(args, screen, HWND(back as _), started);
            std::process::exit(0);
        });
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).into() {
            DispatchMessageW(&message);
        }
    }
}

/// Shows the new dock on all edges at once, lets it hide and come back, and takes a picture.
/// Usage: measure look <folder> <program>
unsafe fn look(args: &[String], screen: RECT, backdrop: HWND, started: u32) {
    const SET_SITUATION: usize = 1; // See src/testing.rs.
    let area = format!("{},{},{},{}", screen.left, screen.top, screen.right, screen.bottom);
    let mut docks: Vec<_> = [(0, 0), (1, 1), (2, 2), (3, 0)]
        .map(|(edge, scene): (i32, i32)| {
            Command::new(&args[1])
                .args(["--area", &area, "--edge", &edge.to_string(), "--scene", &scene.to_string()])
                .spawn()
                .expect("the dock did not start")
        })
        .into();
    let ids: Vec<u32> = docks.iter().map(|dock| dock.id()).collect();
    let tell = |situation: isize| {
        let mut after = None;
        while let Ok(window) = FindWindowExW(None, after.unwrap_or_default(), w!("Dockcraft"), w!("Dockcraft")) {
            let mut process = 0;
            GetWindowThreadProcessId(window, Some(&mut process));
            if ids.contains(&process) {
                let _ = PostMessageW(window, WM_APP + 20, WPARAM(SET_SITUATION), LPARAM(situation));
            }
            after = Some(window);
        }
    };
    let wait = |seconds: f64| {
        let end = now() + seconds;
        while now() < end && last_input() == started {
            thread::sleep(Duration::from_millis(20));
        }
    };
    wait(4.0);
    tell(1 | 8); // An app covers it.
    wait(3.0);
    let hidden = last_input() == started
        && picture(&format!("{}/hidden.bmp", args[0]), backdrop, &ids, RECT { top: screen.top + 1, ..screen });
    tell(0);
    wait(4.0);
    let stopped = last_input() != started;
    let saved =
        !stopped && picture(&format!("{}/edges.bmp", args[0]), backdrop, &ids, RECT { top: screen.top + 1, ..screen });
    println!("pictures saved: {hidden} {saved}");
    for dock in &mut docks {
        println!(
            "still running: {}, memory {:.1} MB",
            matches!(dock.try_wait(), Ok(None)),
            usage(|pid, _| pid == dock.id()).private_ws
        );
        let _ = dock.kill();
    }
    if stopped {
        println!("stopped: someone used the mouse or keyboard");
        std::process::exit(4);
    }
}

/// Measures what each part of the dock costs, for several versions in turn, and the C# dock with snow if its test copy is given.
/// It counts processor cycles: the usual processor time comes in steps of 16 ms, which says little about such short work.
/// Windows' own work on an empty screen is taken off its compositor's share.
/// Usage: measure cost <folder> <where to end at the right> <rounds> <program>... [csharp:program]
unsafe fn cost(args: &[String], mut screen: RECT, started: u32) {
    use dockcraft::widget_state::{Kind, Shown, State};
    screen.right = args[1].parse().expect("a number of pixels");
    let rounds: usize = args[2].parse().expect("a number of rounds");
    if let Ok(size) = std::env::var("COST_SIZE") {
        // Only this much of the screen, such as 700x300, from the bottom.
        let (width, height) = size.split_once('x').expect("a size such as 700x300");
        screen.left = screen.right - width.parse::<i32>().unwrap();
        screen.top = screen.bottom - height.parse::<i32>().unwrap();
    }
    let area = format!("{},{},{},{}", screen.left, screen.top, screen.right, screen.bottom);
    let folder = std::path::Path::new(&args[0]).join("cost");
    let plain = r#"{"ShowStatusBar":false,"Look":{"NoScenery":true}}"#;
    let mut cases = vec![("empty".to_string(), None, String::new(), 0)];
    for program in &args[3..] {
        if let Some(program) = program.strip_prefix("csharp:") {
            cases.push(("C# snow".into(), None, program.into(), 0));
            continue;
        }
        let name = std::path::Path::new(program).file_stem().unwrap().to_string_lossy();
        for (what, settings, count) in [
            ("still", plain, 0),
            ("snow", r#"{"ShowStatusBar":false}"#, 0),
            ("snow, bar", "{}", 0),
            ("3 widgets", "{}", 3),
            ("11 widgets", "{}", 11),
        ] {
            cases.push((format!("{name}: {what}"), Some(settings), program.clone(), count));
        }
    }
    let wait = |seconds: f64| {
        let end = now() + seconds;
        while now() < end && last_input() == started {
            thread::sleep(Duration::from_millis(20));
        }
        last_input() == started
    };
    let clock = |from: (f64, u64)| (std::arch::x86_64::_rdtsc() - from.1) as f64 / (now() - from.0);
    let start = (now(), std::arch::x86_64::_rdtsc());
    let mut seen: Vec<Vec<[f64; 3]>> = vec![vec![]; cases.len()];
    'all: for round in 0..rounds {
        for i in 0..cases.len() {
            let i = if round % 2 == 0 { i } else { cases.len() - 1 - i };
            let (_, settings, program, count) = &cases[i];
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            let mut dock = (!program.is_empty()).then(|| {
                match settings {
                    Some(settings) => {
                        std::fs::write(folder.join("settings.json"), settings).unwrap();
                        let shown = Kind::ALL.into_iter().take(*count).map(|kind| Shown { kind, spot: None }).collect();
                        State { shown, note: "Water the plants.".into(), ..State::load(&folder.join("none.json")) }
                            .save(&folder.join("widgets.json"))
                            .unwrap();
                        Command::new(program)
                            .args(["--area", &area, "--edge", "0", "--scene", "0", "--settings"])
                            .arg(folder.join("settings.json"))
                            .spawn()
                    }
                    None => Command::new(program).env("DOCK_TEST_AREA", &area).env("DOCK_TEST_FOLDER", &folder).spawn(),
                }
                .expect("the dock did not start")
            });
            let id = dock.as_ref().map(|dock| dock.id());
            let mut going = wait(5.0);
            if going {
                let measure = || {
                    (
                        usage(|process, _| Some(process) == id),
                        usage(|_, name| name.eq_ignore_ascii_case("dwm.exe")).cycles,
                        now(),
                    )
                };
                let before = measure();
                going = wait(8.0);
                let after = measure();
                let percent = |from: f64, to: f64| (to - from) / (after.2 - before.2) / clock(start) * 100.0;
                if going {
                    seen[i].push([
                        after.0.private_ws,
                        percent(before.0.cycles, after.0.cycles),
                        percent(before.1, after.1),
                    ]);
                }
            }
            if let Some(dock) = &mut dock {
                let _ = dock.kill();
                let _ = dock.wait();
            }
            if !going {
                println!("stopped: someone used the mouse or keyboard");
                break 'all;
            }
        }
    }
    let middle = |i: usize, what: usize| {
        let mut all: Vec<f64> = seen[i].iter().map(|one| one[what]).collect();
        all.sort_by(f64::total_cmp);
        if all.is_empty() {
            f64::NAN
        } else {
            (all[(all.len() - 1) / 2] + all[all.len() / 2]) / 2.0
        }
    };
    for (i, (name, ..)) in cases.iter().enumerate() {
        let compositor = middle(i, 2) - if i == 0 { 0.0 } else { middle(0, 2) };
        let each: Vec<String> = seen[i].iter().map(|one| format!("{:.2}+{:.2}", one[1], one[2])).collect();
        println!(
            "{name:20} {:5.1} MB  dock {:5.2} %  compositor {compositor:5.2} %   each: {}",
            middle(i, 0),
            middle(i, 1),
            each.join("  ")
        );
    }
}

/// Measures a dock without widgets, with the first three and with all, and takes a picture of all in each scene.
/// Usage: measure widgets <folder> <program> [where to end at the right, if something else is open there]
unsafe fn widgets(args: &[String], mut screen: RECT, backdrop: HWND, started: u32) {
    use dockcraft::widget_state::{Kind, Shown, State};
    screen.right = args.get(2).map_or(screen.right, |right| right.parse().expect("a number of pixels"));
    let wait = |seconds: f64| {
        let end = now() + seconds;
        while now() < end && last_input() == started {
            thread::sleep(Duration::from_millis(20));
        }
        last_input() == started
    };
    for (count, scene) in [(0, 0), (3, 0), (11, 0), (11, 1), (11, 2)] {
        let folder = std::path::Path::new(&args[0]).join(format!("widgets-{count}-{scene}"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("settings.json"), "{}").unwrap();
        let shown = Kind::ALL.into_iter().take(count).map(|kind| Shown { kind, spot: None }).collect();
        State { shown, note: "Water the plants.".into(), ..State::load(&folder.join("none.json")) }
            .save(&folder.join("widgets.json"))
            .unwrap();
        let area = format!("{},{},{},{}", screen.left, screen.top, screen.right, screen.bottom);
        let mut dock = Command::new(&args[1])
            .args(["--area", &area, "--edge", "0", "--scene", &scene.to_string(), "--settings"])
            .arg(folder.join("settings.json"))
            .spawn()
            .expect("the dock did not start");
        let id = dock.id();
        let mut going = wait(6.0);
        if scene == 0 && going {
            let measure = || {
                (usage(|process, _| process == id), usage(|_, name| name.eq_ignore_ascii_case("dwm.exe")).cpu, now())
            };
            let before = measure();
            going = wait(12.0);
            let after = measure();
            let percent = |from: f64, to: f64| (to - from) / (after.2 - before.2) * 100.0;
            println!(
                "{count} widgets: {:.1} MB, {:.2} % of one core, Windows' compositor {:.2} %",
                after.0.private_ws,
                percent(before.0.cpu, after.0.cpu),
                percent(before.1, after.1)
            );
        }
        if going && count > 0 {
            println!(
                "picture saved: {}",
                picture(
                    &format!("{}/widgets-{count}-{scene}.bmp", args[0]),
                    backdrop,
                    &[id],
                    RECT { top: screen.top + 1, ..screen }
                )
            );
        }
        let _ = dock.kill();
        let _ = dock.wait();
        if !going {
            println!("stopped: someone used the mouse or keyboard");
            std::process::exit(4);
        }
    }
}

/// Opens the Start panel of docks at three edges, one after the other, and searches in the last.
/// Usage: measure panel <folder> <program> [where to end at the right, if something else is open there]
unsafe fn panels(args: &[String], mut screen: RECT, backdrop: HWND, started: u32) {
    screen.right = args.get(2).map_or(screen.right, |right| right.parse().expect("a number of pixels"));
    let wait = |seconds: f64| {
        let end = now() + seconds;
        while now() < end {
            if last_input() != started {
                return false;
            }
            thread::sleep(Duration::from_millis(20));
        }
        true
    };
    for (edge, scene) in [(0, 0), (2, 1), (1, 2)] {
        let dock = Driver::start(
            &args[1],
            &format!("look-{edge}"),
            [screen.left, screen.top + 1, screen.right, screen.bottom],
            edge,
            scene,
        );
        dock.click(dock.part(0), WM_LBUTTONDOWN, WM_LBUTTONUP);
        let save = |name: &str| {
            println!(
                "{name}: {}",
                picture(
                    &format!("{}/{name}.bmp", args[0]),
                    backdrop,
                    &[dock.process.id()],
                    RECT { top: screen.top + 1, ..screen }
                )
            )
        };
        if !wait(3.5) {
            break;
        }
        save(&format!("panel-{edge}"));
        if edge == 1 {
            dock.type_text("no");
            if !wait(1.0) {
                break;
            }
            save("search");
        }
        println!("memory {:.1} MB", usage(|pid, _| pid == dock.process.id()).private_ws);
    }
}

/// Shows the window switcher in all three scenes, moving and still, with windows of its own.
/// Usage: measure switcher <folder> <program> [where to end at the right]
unsafe fn switchers(args: &[String], mut screen: RECT, backdrop: HWND, started: u32) {
    screen.right = args.get(2).map_or(screen.right, |right| right.parse().expect("a number of pixels"));
    let area = [screen.left, screen.top + 1, screen.right, screen.bottom];
    open_samples(6, (screen.left + 100, screen.top + 100, 900, 600));
    let wait = |seconds: f64| {
        let end = now() + seconds;
        while now() < end && last_input() == started {
            thread::sleep(Duration::from_millis(5));
        }
        last_input() == started
    };
    for scene in 0..3 {
        let dock = Driver::start(&args[1], &format!("switch-{scene}"), area, 0, scene);
        let save = |name: &str| {
            println!(
                "{name}: {}",
                picture(
                    &format!("{}/{name}-{scene}.bmp", args[0]),
                    backdrop,
                    &[dock.process.id()],
                    RECT { top: screen.top + 1, ..screen }
                )
            )
        };
        dock.ask(Test::SWITCH_STEP, 2);
        if !wait(1.2) {
            break;
        }
        save("still");
        dock.ask(Test::SWITCH_STEP, 2);
        if !wait(0.09) {
            break;
        }
        save("moving");
        let (before, from) = (usage(|pid, _| pid == dock.process.id()), now());
        for _ in 0..8 {
            dock.ask(Test::SWITCH_STEP, 1);
            if !wait(0.25) {
                break;
            }
        }
        let after = usage(|pid, _| pid == dock.process.id());
        println!(
            "switching all the time: processor {:.1}% of one core, memory {:.1} MB",
            (after.cpu - before.cpu) / (now() - from) * 100.0,
            after.private_ws
        );
    }
}

/// Measures the finished dock doing everything, and at rest next to another program that is only watched.
/// Usage: measure full <program> <name of the other program> [where to end at the right]
unsafe fn full(args: &[String], mut screen: RECT, started: u32) {
    screen.right = args.get(2).map_or(screen.right, |right| right.parse().expect("a number of pixels"));
    let wait = |seconds: f64| {
        let end = now() + seconds;
        while now() < end && last_input() == started {
            thread::sleep(Duration::from_millis(5));
        }
    };
    let launched = now();
    let dock = Driver::start(&args[0], "full", [screen.left, screen.top + 1, screen.right, screen.bottom], 0, 0);
    let id = dock.process.id();
    println!("answers after {:.0} ms", (now() - launched) * 1000.0);
    wait(5.0);
    let phase = |name: &str, act: &mut dyn FnMut()| {
        let read =
            || (now(), usage(|pid, _| pid == id), usage(|_, name| name == args[1]), usage(|_, name| name == "dwm.exe"));
        let (from, own, other, dwm) = read();
        act();
        let (to, own_after, other_after, dwm_after) = read();
        if last_input() != started {
            println!("stopped: someone used the mouse or keyboard");
            return;
        }
        let share = |after: Usage, before: Usage| (after.cpu - before.cpu) / (to - from) * 100.0;
        println!(
            "{name:12} dock {:5.2}% {:6.1} of {:6.1} MB   {} {:5.2}% {:6.1} of {:6.1} MB   dwm {:5.2}%",
            share(own_after, own),
            own_after.private_ws,
            own_after.private,
            args[1],
            share(other_after, other),
            other_after.private_ws,
            other_after.private,
            share(dwm_after, dwm)
        );
    };
    phase("snowing", &mut || wait(10.0));
    dock.ask(Test::SET_SITUATION, Test::COVERED as isize); // An app is over the scenery, so nothing moves.
    wait(1.0);
    phase("still", &mut || wait(15.0));
    println!("shown while still: {}", !dock.state().away);
    dock.ask(Test::SET_SITUATION, 0);
    let mouse = |x: i32, y: i32| dock.ask(Test::SET_MOUSE, (y as isize) << 16 | (x as isize & 0xFFFF));
    let parts = dock.state().parts.min(10);
    phase("hovering", &mut || {
        for i in 0..20 {
            let (x, y) = dock.part(i % parts);
            dock.send(WM_MOUSEMOVE, x, y);
            wait(0.25);
        }
    });
    phase("hiding", &mut || {
        for _ in 0..5 {
            mouse(-1, -1);
            dock.ask(Test::SET_SITUATION, 9);
            wait(0.9);
            dock.ask(Test::SET_SITUATION, 0);
            wait(0.9);
        }
    });
    phase("Start panel", &mut || {
        for _ in 0..4 {
            let (x, y) = dock.part(0);
            dock.click((x, y), WM_LBUTTONDOWN, WM_LBUTTONUP);
            wait(0.8);
        }
    });
    phase("after it all", &mut || wait(6.0));
}

/// Goes through the Customize window and changes the dock with it.
/// Usage: measure customize <folder> <program> [where to end at the right]
unsafe fn customize(args: &[String], mut screen: RECT, backdrop: HWND, started: u32) {
    screen.right = args.get(2).map_or(screen.right, |right| right.parse().expect("a number of pixels"));
    let area = [screen.left, screen.top + 1, screen.right, screen.bottom];
    let dock = Driver::start(&args[1], "customize-pictures", area, 0, 0);
    let wait = |seconds: f64| {
        let end = now() + seconds;
        while now() < end && last_input() == started {
            thread::sleep(Duration::from_millis(20));
        }
        last_input() == started
    };
    let (x, y) = dock.part(1);
    dock.ask(Test::SET_MENU_CHOICE, 7);
    dock.send(WM_RBUTTONUP, x, y);
    // Pages come first, then two buttons, then the options of the open page.
    let steps: [(&str, &[usize]); 7] = [
        ("1-place", &[]),
        ("2-colors", &[1]),
        ("3-scenery", &[2]),
        ("4-show", &[3]),
        ("5-keys", &[4]),
        ("6-night-corner", &[2, 9, 1, 8, 17, 0, 11, 18]),
        ("7-left-plum", &[2, 8, 1, 10, 18, 0, 9, 12]),
    ];
    for (name, clicks) in steps {
        clicks.iter().for_each(|i| dock.customize(*i));
        if !wait(2.6) {
            println!("stopped: someone used the mouse or keyboard");
            return;
        }
        println!(
            "{name}: {}",
            picture(
                &format!("{}/{name}.bmp", args[0]),
                backdrop,
                &[dock.process.id()],
                RECT { top: screen.top + 1, ..screen }
            )
        );
    }
}

/// Takes pictures of the pages that someone new sees.
/// Usage: measure setup <folder> <program> [where to end at the right]
unsafe fn setup(args: &[String], mut screen: RECT, backdrop: HWND, started: u32) {
    screen.right = args.get(2).map_or(screen.right, |right| right.parse().expect("a number of pixels"));
    let area = [screen.left, screen.top + 1, screen.right, screen.bottom];
    let mut dock = Driver::start_with(&args[1], "setup-pictures", area, 0, 0, None);
    dock.until("the setup opens", |dock| dock.sees("Dockcraft Customize"));
    const NEXT: usize = 5;
    for page in 1..=5 {
        let end = now() + 2.6;
        while now() < end && last_input() == started {
            thread::sleep(Duration::from_millis(20));
        }
        if last_input() != started {
            println!("stopped: someone used the mouse or keyboard");
            return;
        }
        println!(
            "page {page}: {}",
            picture(
                &format!("{}/{page}.bmp", args[0]),
                backdrop,
                &[dock.process.id()],
                RECT { top: screen.top + 1, ..screen }
            )
        );
        dock.customize(NEXT);
    }
}

/// Takes pictures of the windows that install and remove the dock. Nothing is installed.
/// Usage: measure installer <folder> [where to end at the right]
unsafe fn installer(args: &[String], mut screen: RECT, backdrop: HWND, started: u32) {
    use dockcraft::install::Places;
    use dockcraft::install_window::{self, Job};
    screen.right = args.get(1).map_or(screen.right, |right| right.parse().expect("a number of pixels"));
    let area = RECT { top: screen.top + 1, ..screen };
    let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(backdrop);
    for (name, job) in [("install", Job::Install(b"")), ("remove", Job::Remove)] {
        let places = Places::pretended(&std::env::temp_dir().join("dockcraft-test-pictures"));
        let window = thread::spawn(move || {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
            install_window::run(job, places, area, dpi as f32 / 96.0, true).unwrap();
        });
        let end = now() + 2.0;
        while now() < end && last_input() == started {
            thread::sleep(Duration::from_millis(20));
        }
        println!(
            "{name}: {}",
            last_input() == started
                && picture(&format!("{}/{name}.bmp", args[0]), backdrop, &[std::process::id()], area)
        );
        let shown = dockcraft::testing::window_of(std::process::id(), "Dockcraft installer");
        let _ = SendMessageW(shown, WM_CLOSE, WPARAM(0), LPARAM(0));
        window.join().unwrap();
    }
}

unsafe fn run(args: Vec<String>, screen: RECT, backdrop: HWND, started: u32) {
    let (on, stop, frames) =
        (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(vec![])));
    let watcher = {
        let (on, stop, frames) = (on.clone(), stop.clone(), frames.clone());
        thread::spawn(move || watch(screen, on, stop, frames))
    };
    thread::sleep(Duration::from_millis(500));
    on.store(true, Relaxed); // Remembers the empty column.
    thread::sleep(Duration::from_millis(400));
    let _ = InvalidateRect(backdrop, None, false);
    thread::sleep(Duration::from_millis(400));
    on.store(false, Relaxed);

    if args[0] == "look" {
        look(&args[1..], screen, backdrop, started);
        return;
    }
    if args[0] == "cost" {
        cost(&args[1..], screen, started);
        return;
    }
    if args[0] == "widgets" {
        widgets(&args[1..], screen, backdrop, started);
        return;
    }
    if args[0] == "panel" {
        panels(&args[1..], screen, backdrop, started);
        return;
    }
    if args[0] == "installer" {
        installer(&args[1..], screen, backdrop, started);
        return;
    }
    if args[0] == "setup" {
        setup(&args[1..], screen, backdrop, started);
        return;
    }
    if args[0] == "customize" {
        customize(&args[1..], screen, backdrop, started);
        return;
    }
    if args[0] == "full" {
        full(&args[1..], screen, started);
        return;
    }
    if args[0] == "switcher" {
        switchers(&args[1..], screen, backdrop, started);
        return;
    }
    let args = &args[1..]; // The small trial docks: measure trial <picture.bmp> <program> [flags]
    let center = (screen.left + screen.right) / 2;
    let mut child = None;
    let wait = |seconds: f64, child: &mut Option<std::process::Child>| {
        let end = now() + seconds;
        while now() < end {
            if last_input() != started {
                if let Some(c) = child {
                    let _ = c.kill();
                }
                println!("stopped: someone used the mouse or keyboard");
                std::process::exit(4);
            }
            thread::sleep(Duration::from_secs_f64((end - now()).clamp(0.0, 0.02)));
        }
    };
    let gpu = Counter::new(r"\GPU Engine(*)\Utilization Percentage");
    let dwm = || usage(|_, name| name.eq_ignore_ascii_case("dwm.exe")).cpu;
    // Processor use as a share of one core, over a phase: the dock's own and that of the DWM, which draws the screen.
    let phase = |name: &str,
                 seconds: f64,
                 child: &mut Option<std::process::Child>,
                 act: &mut dyn FnMut(&mut Option<std::process::Child>)| {
        let id = child.as_ref().map(|c| c.id());
        let own = || usage(|pid, _| Some(pid) == id);
        let (from, before, dwm_before) = (now(), own(), dwm());
        gpu.sum();
        act(child);
        wait(seconds, child);
        let (time, after, dwm_after, gpu_now) = (now() - from, own(), dwm(), gpu.sum());
        println!("{name:9} dock {:5.2}%  dwm {:5.2}%  gpu {gpu_now:5.2}%  memory: private in use {:6.1}  private {:6.1}  all {:6.1} MB",
            (after.cpu - before.cpu) / time * 100.0, (dwm_after - dwm_before) / time * 100.0, after.private_ws, after.private, after.ws);
    };
    phase("empty", 4.0, &mut child, &mut |_| ());

    let launched = now();
    child = Some(
        Command::new(&args[1])
            .args([center.to_string(), screen.bottom.to_string()])
            .args(&args[2..])
            .spawn()
            .expect("the dock did not start"),
    );
    let id = child.as_ref().unwrap().id();
    let window = loop {
        if let Some(window) = dock_window(id) {
            break window;
        }
        if now() - launched > 10.0 {
            let _ = child.unwrap().kill();
            println!("the dock did not show up");
            return;
        }
        thread::sleep(Duration::from_millis(2));
    };
    println!("start     {:.0} ms until its window shows", (now() - launched) * 1000.0);
    let send = |what: usize, icon: isize| {
        let _ = PostMessageW(window, COMMAND, WPARAM(what), LPARAM(icon));
        now()
    };
    phase("growing", 3.0, &mut child, &mut |_| ());
    phase("snowing", 12.0, &mut child, &mut |_| ());
    println!(
        "gpu memory {:.1} MB",
        Counter::new(&format!(r"\GPU Process Memory(pid_{id}_*)\Total Committed")).sum() / 1048576.0
    );

    let mut slides = vec![];
    phase("sliding", 0.0, &mut child, &mut |child| {
        on.store(true, Relaxed);
        wait(0.6, child);
        for _ in 0..6 {
            slides.push((1, send(1, 0)));
            wait(0.7, child);
            slides.push((2, send(2, 0)));
            wait(0.9, child);
        }
    });
    let mut hovers = vec![];
    phase("hovering", 0.0, &mut child, &mut |child| {
        send(5, 0); // No snow, so that every frame comes from the icons.
        wait(0.5, child);
        for i in 0..20 {
            hovers.push(send(3, i % 10));
            wait(0.25, child);
        }
        send(4, 0);
        wait(0.4, child);
        on.store(false, Relaxed);
    });
    phase("at rest", 6.0, &mut child, &mut |_| ());
    let area = RECT { left: center - 330, top: screen.bottom - 230, right: center + 330, bottom: screen.bottom };
    println!(
        "picture   {}",
        if picture(&args[0], backdrop, &[id], area) { "saved" } else { "not taken: another window was in the way" }
    );

    stop.store(true, Relaxed);
    if let Ok(Err(e)) = watcher.join() {
        println!("watching the frames failed: {e}");
    }
    let frames = frames.lock().unwrap();
    for (what, name) in [(2, "slide in"), (1, "slide out")] {
        let (mut shown, mut longest, mut delay, mut length) = (vec![], 0f64, vec![], vec![]);
        for (_, from) in slides.iter().filter(|s| s.0 == what) {
            let mut moves = vec![];
            let mut last = None;
            for f in frames.iter().filter(|f| f.time > from - 0.1 && f.time < from + 0.65) {
                if f.time > *from && last.is_some_and(|l| l != f.top) {
                    moves.push(f.time);
                }
                last = Some(f.top);
            }
            if moves.len() < 2 {
                continue;
            }
            shown.push(moves.len());
            delay.push((moves[0] - from) * 1000.0);
            length.push((moves[moves.len() - 1] - moves[0]) * 1000.0);
            longest = moves.windows(2).map(|p| (p[1] - p[0]) * 1000.0).fold(longest, f64::max);
        }
        println!("{name:9} steps seen {shown:?}, lasting {:.0?} ms, longest wait between two {longest:.1} ms, starts after {delay:.0?} ms", length);
    }
    let seen: Vec<usize> =
        hovers.iter().map(|from| frames.iter().filter(|f| f.time > *from && f.time < from + 0.25).count()).collect();
    println!("hover     frames seen for each 150 ms growth {seen:?}");
    let _ = PostMessageW(window, WM_CLOSE, WPARAM(0), LPARAM(0));
    thread::sleep(Duration::from_millis(1500));
    let mut child = child.unwrap();
    if !matches!(child.try_wait(), Ok(Some(_))) {
        let _ = child.kill();
        println!("closing   had to be forced");
    }
}
