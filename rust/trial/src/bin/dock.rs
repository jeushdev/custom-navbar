//! The small dock in Rust: glass, icons that grow under the mouse, a clock and the snow scene.
//! Windows' own compositor (the DWM) runs every animation, so nothing has to be redrawn while something moves.
#![windows_subsystem = "windows"]
#[path = "../scene.rs"]
mod scene;

use scene::{Scene, ROOM, ROOM_ABOVE};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::{Size, TimeSpan};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::*;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

const COMMAND: u32 = WM_APP + 1; // 1 hide, 2 show, 3 hover icon, 4 leave icon, 5 calm, 6 snow
const WM_MOUSELEAVE: u32 = 0x02A3;
const THICKNESS: f32 = 44.0;
const GAP: f32 = 8.0;
const CELL_WIDTH: f32 = 36.0;
const ICON: f32 = 24.0;
const PADDING: f32 = 9.5; // The border's 1.5 and 8 inside it.
const GROW_TIME: f64 = 1.8;

struct Dock {
    compositor: Compositor,
    window: HWND,
    scenery: HWND,
    slider: [ContainerVisual; 2],
    icons: Vec<SpriteVisual>,
    dc_surface: CompositionDrawingSurface,
    scene: Scene,
    scale: f32,
    slide_by: f32,
    growth: f64,
    calm: bool,
    paused: bool,
    last_step: Instant,
    last_particle: Instant,
    hovered: Option<usize>,
    slide_done: Option<Instant>,
    _targets: [DesktopWindowTarget; 2],
    _queue: DispatcherQueueController,
}

thread_local!(static DOCK: RefCell<Option<Dock>> = const { RefCell::new(None) });

fn main() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let args: Vec<String> = std::env::args().collect();
        let number = |i: usize| args.get(i).and_then(|a| a.parse::<i32>().ok()).unwrap_or(0);
        let dock = build(number(1), number(2), args.iter().any(|a| a == "--warp"))?;
        for window in [dock.window, dock.scenery] {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        }
        SetTimer(dock.window, 1, 33, None);
        DOCK.with(|d| *d.borrow_mut() = Some(dock));
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).into() {
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

/// Puts the dock's bottom center near (center, bottom), the middle of the screen's lower edge.
unsafe fn build(center: i32, bottom: i32, warp: bool) -> Result<Dock> {
    let queue = CreateDispatcherQueueController(DispatcherQueueOptions {
        dwSize: size_of::<DispatcherQueueOptions>() as u32,
        threadType: DQTYPE_THREAD_CURRENT,
        apartmentType: DQTAT_COM_NONE,
    })?;
    let compositor = Compositor::new()?;
    let (mut dpi, mut dpi_y) = (96, 96);
    GetDpiForMonitor(
        MonitorFromPoint(POINT { x: center, y: bottom - 1 }, MONITOR_DEFAULTTONEAREST),
        MDT_EFFECTIVE_DPI,
        &mut dpi,
        &mut dpi_y,
    )?;
    let scale = dpi as f32 / 96.0;
    let px = |v: f32| (v * scale).round();

    let mut device = None;
    let kind = if warp { D3D_DRIVER_TYPE_WARP } else { D3D_DRIVER_TYPE_HARDWARE };
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT
        | D3D11_CREATE_DEVICE_SINGLETHREADED
        | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
    D3D11CreateDevice(None, kind, None, flags, None, D3D11_SDK_VERSION, Some(&mut device), None, None)?;
    let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
    let d2d = factory.CreateDevice(&device.unwrap().cast::<IDXGIDevice>()?)?;
    let graphics = compositor.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&d2d)?;

    let writer: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
    let font = writer.CreateTextFormat(
        w!("Segoe UI Variable Text"),
        None,
        DWRITE_FONT_WEIGHT_NORMAL,
        DWRITE_FONT_STYLE_NORMAL,
        DWRITE_FONT_STRETCH_NORMAL,
        12.0 * scale,
        w!("en-us"),
    )?;
    let lines =
        [w!("8:45 PM"), w!("Sat 26 Dec")].map(|text| writer.CreateTextLayout(text.as_wide(), &font, 400.0, 100.0));
    let lines = lines.into_iter().collect::<Result<Vec<_>>>()?;
    let mut sizes = [DWRITE_TEXT_METRICS::default(); 2];
    for (line, size) in lines.iter().zip(&mut sizes) {
        line.GetMetrics(size)?;
    }
    let (text_width, line_height) = (sizes[0].width.max(sizes[1].width).ceil(), sizes[0].height);

    let paths = icon_paths();
    let line_x = px(PADDING) + paths.len() as f32 * px(CELL_WIDTH) + px(8.0);
    let text_x = line_x + 1.5 * scale + px(14.0);
    let (width, height) = ((text_x + text_width + px(6.0 + PADDING)).round(), px(THICKNESS));
    let cell = (3.0 * scale).round();
    let scene = Scene::new((width / cell).round() as i32, (height / cell).round() as i32);
    let (left, top) = ((center as f32 - width / 2.0).round(), bottom as f32 - px(GAP) - height);
    let (scenery_x, scenery_y) = (left - ROOM as f32 * cell, top - ROOM_ABOVE as f32 * cell);
    let slide_by = bottom as f32 - scenery_y;

    let module = GetModuleHandleW(None)?;
    let class = w!("DockTrialRust");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(on_message),
        hInstance: module.into(),
        lpszClassName: class,
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        ..Default::default()
    });
    let overlay = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let window = CreateWindowExW(
        overlay,
        class,
        w!("Dock trial"),
        WS_POPUP,
        left as i32,
        top as i32,
        width as i32,
        bottom - top as i32,
        None,
        None,
        module,
        None,
    )?;
    let scenery = CreateWindowExW(
        overlay | WS_EX_LAYERED | WS_EX_TRANSPARENT,
        class,
        w!("Dock trial scenery"),
        WS_POPUP,
        scenery_x as i32,
        scenery_y as i32,
        scene.width * cell as i32,
        (scene.height * cell as i32).min(bottom - scenery_y as i32),
        window,
        None,
        module,
        None,
    )?;
    SetLayeredWindowAttributes(scenery, COLORREF(0), 255, LWA_ALPHA)?;
    let yes = BOOL(1);
    DwmSetWindowAttribute(window, DWMWA_USE_HOSTBACKDROPBRUSH, &yes as *const _ as _, 4)?;

    let interop: ICompositorDesktopInterop = compositor.cast()?;
    let target = interop.CreateDesktopWindowTarget(window, false)?;
    let scenery_target = interop.CreateDesktopWindowTarget(scenery, false)?;
    let slider = [compositor.CreateContainerVisual()?, compositor.CreateContainerVisual()?];
    target.SetRoot(&slider[0])?;
    scenery_target.SetRoot(&slider[1])?;

    // The glass.
    let size = Vector2 { X: width, Y: height };
    let shape = compositor.CreateRoundedRectangleGeometry()?;
    shape.SetSize(size)?;
    shape.SetCornerRadius(Vector2 { X: px(14.0), Y: px(14.0) })?;
    let glass = compositor.CreateContainerVisual()?;
    glass.SetSize(size)?;
    glass.SetClip(&compositor.CreateGeometricClipWithGeometry(&shape)?)?;
    let tint = compositor.CreateColorBrushWithColor(Color { A: 0xAD, R: 0x26, G: 0x26, B: 0x24 })?;
    for brush in [compositor.CreateHostBackdropBrush()?.cast::<CompositionBrush>()?, tint.cast()?] {
        add_sprite(&compositor, &glass, &brush, 0.0, 0.0, width, height)?;
    }
    slider[0].Children()?.InsertAtTop(&glass)?;

    let border = compositor.CreateRoundedRectangleGeometry()?;
    let stroke = 1.5 * scale;
    border.SetOffset(Vector2 { X: stroke / 2.0, Y: stroke / 2.0 })?;
    border.SetSize(Vector2 { X: width - stroke, Y: height - stroke })?;
    border.SetCornerRadius(Vector2 { X: px(14.0) - stroke / 2.0, Y: px(14.0) - stroke / 2.0 })?;
    let outline = compositor.CreateSpriteShapeWithGeometry(&border)?;
    outline.SetStrokeBrush(&compositor.CreateColorBrushWithColor(Color { A: 0x5C, R: 255, G: 255, B: 255 })?)?;
    outline.SetStrokeThickness(stroke)?;
    let shapes = compositor.CreateShapeVisual()?;
    shapes.SetSize(size)?;
    shapes.Shapes()?.Append(&outline)?;
    slider[0].Children()?.InsertAtTop(&shapes)?;

    // Icons with their dots, the line and the clock.
    let surface = |w: f32, h: f32| {
        graphics.CreateDrawingSurface(
            Size { Width: w, Height: h },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )
    };
    let light = compositor.CreateColorBrushWithColor(Color { A: 255, R: 0xF2, G: 0xF2, B: 0xF5 })?;
    let mut icons = vec![];
    for (i, path) in paths.iter().enumerate() {
        let (pixels, w, h) = shell_icon(path)?;
        let side = px(ICON);
        let picture = surface(side, side)?;
        paint(&picture, |dc| {
            let bitmap = bitmap(dc, &pixels, w, h)?;
            dc.DrawBitmap(
                &bitmap,
                Some(&rect(0.0, 0.0, side, side)),
                1.0,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
            Ok(())
        })?;
        let x = px(PADDING) + i as f32 * px(CELL_WIDTH);
        let y = ((height + 2.0 * scale - side) / 2.0).round();
        let icon = add_sprite(
            &compositor,
            &slider[0],
            &compositor.CreateSurfaceBrushWithSurface(&picture)?.cast()?,
            x + (px(CELL_WIDTH) - side) / 2.0,
            y,
            side,
            side,
        )?;
        icon.SetCenterPoint(Vector3 { X: side / 2.0, Y: side / 2.0, Z: 0.0 })?;
        icons.push(icon);
        add_sprite(&compositor, &slider[0], &light.cast()?, x + px(16.0), px(37.0), px(4.0), px(3.0))?;
    }
    let faint = compositor.CreateColorBrushWithColor(Color { A: 0x33, R: 255, G: 255, B: 255 })?;
    add_sprite(&compositor, &slider[0], &faint.cast()?, line_x, px(12.0), 1.5 * scale, px(22.0))?;
    let clock = surface(text_width, line_height * 2.0)?;
    paint(&clock, |dc| {
        let ink = dc.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.949, g: 0.949, b: 0.961, a: 1.0 }, None)?;
        dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        for (i, line) in lines.iter().enumerate() {
            dc.DrawTextLayout(
                D2D_POINT_2F { x: 0.0, y: i as f32 * line_height },
                line,
                &ink,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        Ok(())
    })?;
    add_sprite(
        &compositor,
        &slider[0],
        &compositor.CreateSurfaceBrushWithSurface(&clock)?.cast()?,
        text_x,
        ((height + scale - 2.0 * line_height) / 2.0).round(),
        text_width,
        line_height * 2.0,
    )?;

    // The scenery is one small picture, drawn larger with sharp pixels.
    let picture = surface(scene.width as f32, scene.height as f32)?;
    let brush = compositor.CreateSurfaceBrushWithSurface(&picture)?;
    brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
    brush.SetStretch(CompositionStretch::Fill)?;
    add_sprite(
        &compositor,
        &slider[1],
        &brush.cast()?,
        0.0,
        0.0,
        scene.width as f32 * cell,
        scene.height as f32 * cell,
    )?;

    Ok(Dock {
        compositor,
        window,
        scenery,
        slider,
        icons,
        dc_surface: picture,
        scene,
        scale,
        slide_by,
        growth: 0.0,
        calm: false,
        paused: false,
        last_step: Instant::now(),
        last_particle: Instant::now(),
        hovered: None,
        slide_done: None,
        _targets: [target, scenery_target],
        _queue: queue,
    })
}

fn add_sprite(
    compositor: &Compositor,
    parent: &ContainerVisual,
    brush: &CompositionBrush,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> Result<SpriteVisual> {
    let sprite = compositor.CreateSpriteVisual()?;
    sprite.SetBrush(brush)?;
    sprite.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
    sprite.SetSize(Vector2 { X: w, Y: h })?;
    parent.Children()?.InsertAtTop(&sprite)?;
    Ok(sprite)
}

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F { left, top, right, bottom }
}

/// Draws into a surface that the compositor shows.
unsafe fn paint(
    surface: &CompositionDrawingSurface,
    draw: impl FnOnce(&ID2D1DeviceContext) -> Result<()>,
) -> Result<()> {
    let surface: ICompositionDrawingSurfaceInterop = surface.cast()?;
    let mut at = POINT::default();
    let dc: ID2D1DeviceContext = surface.BeginDraw(None, &mut at)?;
    dc.SetDpi(96.0, 96.0);
    dc.SetTransform(&windows::Foundation::Numerics::Matrix3x2::translation(at.x as f32, at.y as f32));
    dc.Clear(Some(&D2D1_COLOR_F::default()));
    let drawn = draw(&dc);
    surface.EndDraw()?;
    drawn
}

unsafe fn bitmap(dc: &ID2D1DeviceContext, pixels: &[u32], width: i32, height: i32) -> Result<ID2D1Bitmap1> {
    let format = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        ..Default::default()
    };
    dc.CreateBitmap(
        D2D_SIZE_U { width: width as u32, height: height as u32 },
        Some(pixels.as_ptr() as _),
        width as u32 * 4,
        &format,
    )
}

fn icon_paths() -> Vec<&'static str> {
    vec![
        r"C:\Windows\explorer.exe",
        r"C:\Windows\System32\notepad.exe",
        r"C:\Windows\regedit.exe",
        r"C:\Windows\System32\cmd.exe",
        r"C:\Windows\System32\charmap.exe",
        r"C:\Windows\System32\Taskmgr.exe",
        r"C:\Windows\System32\control.exe",
        r"C:\Windows\System32\mmc.exe",
        r"C:\Windows\System32\cleanmgr.exe",
        r"C:\Windows\System32\dfrgui.exe",
    ]
}

/// The full-size icon Windows shows for a file, with colors already faded by their transparency.
unsafe fn shell_icon(path: &str) -> Result<(Vec<u32>, i32, i32)> {
    let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
    let handle = item.GetImage(SIZE { cx: 96, cy: 96 }, SIIGBF_ICONONLY)?;
    let mut info = BITMAP::default();
    GetObjectW(handle, size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as _));
    let (width, height) = (info.bmWidth, info.bmHeight);
    let mut header = BITMAPINFO {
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
    let mut pixels = vec![0u32; (width * height) as usize];
    let screen = GetDC(None);
    GetDIBits(screen, handle, 0, height as u32, Some(pixels.as_mut_ptr() as _), &mut header, DIB_RGB_COLORS);
    ReleaseDC(None, screen);
    let _ = DeleteObject(handle);
    let parts = |p: u32| (p >> 24, p >> 16 & 255, p >> 8 & 255, p & 255);
    let full_brightness = pixels.iter().any(|&p| {
        let (a, r, g, b) = parts(p);
        r.max(g).max(b) > a
    });
    if full_brightness {
        for p in &mut pixels {
            let (a, r, g, b) = parts(*p);
            *p = a << 24 | (r * a / 255) << 16 | (g * a / 255) << 8 | b * a / 255;
        }
    }
    Ok((pixels, width, height))
}

fn time_span(ms: u64) -> TimeSpan {
    Duration::from_millis(ms).into()
}

impl Dock {
    /// One step of the scenery: growing at 30 steps a second, then snow at 12.
    unsafe fn step(&mut self) -> Result<()> {
        if self.slide_done.is_some_and(|done| Instant::now() >= done) {
            self.slide_done = None;
            self.paused = false;
            self.last_step = Instant::now();
        }
        if self.paused || (self.growth >= 1.0 && self.calm) {
            return Ok(());
        }
        let now = Instant::now();
        let was_growing = self.growth < 1.0;
        self.growth = (self.growth + (now - self.last_step).as_secs_f64() / GROW_TIME).clamp(0.1, 1.0);
        self.last_step = now;
        let moves = now - self.last_particle >= Duration::from_millis(72);
        if moves {
            self.last_particle = now;
        }
        self.redraw(moves)?;
        if was_growing && self.growth >= 1.0 {
            SetTimer(self.window, 1, 80, None);
        }
        Ok(())
    }

    unsafe fn redraw(&mut self, moves: bool) -> Result<()> {
        self.scene.draw(self.growth, !self.calm, moves);
        let scene = &self.scene;
        paint(&self.dc_surface, |dc| {
            let picture = bitmap(dc, &scene.frame, scene.width, scene.height)?;
            dc.DrawBitmap(&picture, None, 1.0, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            Ok(())
        })
    }

    unsafe fn slide(&mut self, show: bool) -> Result<()> {
        let animation = self.compositor.CreateVector3KeyFrameAnimation()?;
        let linear = self.compositor.CreateLinearEasingFunction()?;
        let time = if show { 420 } else { 300 };
        const STEPS: i32 = 42;
        for i in 0..=STEPS {
            let t = i as f32 / STEPS as f32;
            let hidden = if show { -(1.9 * (t - 1.0).powi(3) + 0.9 * (t - 1.0).powi(2)) } else { t.powi(3) };
            animation.InsertKeyFrameWithEasingFunction(
                t,
                Vector3 { X: 0.0, Y: hidden * self.slide_by, Z: 0.0 },
                &linear,
            )?;
        }
        animation.SetDuration(time_span(time))?;
        for part in &self.slider {
            part.StartAnimation(h!("Offset"), &animation)?;
        }
        self.paused = true;
        self.slide_done = show.then(|| Instant::now() + Duration::from_millis(time));
        Ok(())
    }

    fn hover(&mut self, icon: Option<usize>) -> Result<()> {
        if icon == self.hovered {
            return Ok(());
        }
        for (i, size) in [(self.hovered, 1.0), (icon, 1.12f32)] {
            let Some(sprite) = i.and_then(|i| self.icons.get(i)) else { continue };
            let grow = self.compositor.CreateVector3KeyFrameAnimation()?;
            let linear = self.compositor.CreateLinearEasingFunction()?;
            grow.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: size, Y: size, Z: 1.0 }, &linear)?;
            grow.SetDuration(time_span(150))?;
            sprite.StartAnimation(h!("Scale"), &grow)?;
            let lift = self.compositor.CreateScalarKeyFrameAnimation()?;
            let resting = ((THICKNESS + 2.0 - ICON) / 2.0 * self.scale).round();
            lift.InsertKeyFrameWithEasingFunction(
                1.0,
                resting - if size > 1.0 { 3.0 * self.scale } else { 0.0 },
                &linear,
            )?;
            lift.SetDuration(time_span(150))?;
            sprite.StartAnimation(h!("Offset.Y"), &lift)?;
        }
        self.hovered = icon;
        Ok(())
    }

    unsafe fn command(&mut self, what: usize, icon: usize) -> Result<()> {
        match what {
            1 | 2 => self.slide(what == 2),
            3 => self.hover(Some(icon)),
            4 => self.hover(None),
            _ => {
                self.calm = what == 5;
                if self.calm {
                    KillTimer(self.window, 1)?; // Nothing moves, so nothing needs to run.
                } else {
                    SetTimer(self.window, 1, 80, None);
                }
                self.redraw(false)
            }
        }
    }
}

extern "system" fn on_message(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let handled = DOCK.with(|cell| {
            let Ok(mut cell) = cell.try_borrow_mut() else { return None };
            let dock = cell.as_mut()?;
            if hwnd != dock.window {
                return None;
            }
            match message {
                WM_TIMER => Some(dock.step()),
                COMMAND => Some(dock.command(w.0, l.0 as usize)),
                WM_MOUSEMOVE => {
                    let x = (l.0 & 0xFFFF) as i16 as f32 / dock.scale - PADDING;
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut track);
                    let icon = (x >= 0.0).then(|| (x / CELL_WIDTH) as usize).filter(|i| *i < dock.icons.len());
                    Some(dock.hover(icon))
                }
                WM_MOUSELEAVE => Some(dock.hover(None)),
                _ => None,
            }
        });
        match (message, handled) {
            (_, Some(result)) => {
                result.expect("the dock could not draw");
                LRESULT(0)
            }
            (WM_CLOSE, _) => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, message, w, l),
        }
    }
}
