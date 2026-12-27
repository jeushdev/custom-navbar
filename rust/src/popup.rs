//! Small windows next to the dock, such as the tooltips and the list of tray icons.
use crate::graphics::{paint, Graphics, Pen, Place};
use crate::readable::hide_picture;
use windows::core::{w, Interface, Result};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::SpriteVisual;

pub const BACK: u32 = 0xF0262624;

pub struct Popup {
    pub window: HWND,
    graphics: Graphics,
    picture: SpriteVisual,
    _target: DesktopWindowTarget,
    pub is_open: bool,
}

impl Popup {
    /// Messages of the window go to the given procedure, or nowhere: then clicks go through it.
    pub fn new(graphics: &Graphics, owner: HWND, procedure: Option<WNDPROC>) -> Result<Self> {
        unsafe extern "system" fn usual(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            hide_picture(window, message, w, l).unwrap_or_else(|| DefWindowProcW(window, message, w, l))
        }
        unsafe {
            let module = GetModuleHandleW(None)?;
            let class = if procedure.is_some() { w!("Dockcraft popup") } else { w!("Dockcraft tooltip") };
            RegisterClassW(&WNDCLASSW {
                style: CS_DBLCLKS,
                lpfnWndProc: procedure.unwrap_or(Some(usual)),
                hInstance: module.into(),
                lpszClassName: class,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            });
            let through = if procedure.is_some() { WINDOW_EX_STYLE(0) } else { WS_EX_LAYERED | WS_EX_TRANSPARENT };
            let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | through;
            let window = CreateWindowExW(style, class, class, WS_POPUP, 0, 0, 0, 0, owner, None, module, None)?;
            if procedure.is_none() {
                SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)?;
            }
            let target =
                graphics.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(window, false)?;
            let picture = graphics.compositor.CreateSpriteVisual()?;
            target.SetRoot(&picture)?;
            Ok(Popup { window, graphics: graphics.clone(), picture, _target: target, is_open: false })
        }
    }

    /// Draws it and shows it at this place on the screen.
    pub fn show(&mut self, place: RECT, draw: impl FnOnce(&Pen, Place) -> Result<()>) -> Result<()> {
        let (width, height) = (place.right - place.left, place.bottom - place.top);
        let whole = Place { x: 0.0, y: 0.0, width: width as f32, height: height as f32 };
        let surface = self.graphics.surface(whole.width, whole.height)?;
        paint(&surface, |pen| draw(pen, whole))?;
        self.picture.SetBrush(&self.graphics.compositor.CreateSurfaceBrushWithSurface(&surface)?)?;
        self.picture.SetSize(windows::Foundation::Numerics::Vector2 { X: whole.width, Y: whole.height })?;
        unsafe {
            SetWindowPos(
                self.window,
                HWND_TOPMOST,
                place.left,
                place.top,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?;
        }
        self.is_open = true;
        Ok(())
    }

    pub fn hide(&mut self) {
        if std::mem::take(&mut self.is_open) {
            let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
        }
    }
}

/// Moves a place onto the screen if it reaches past a side.
pub fn keep_on(screen: RECT, place: RECT) -> RECT {
    let (width, height) = (place.right - place.left, place.bottom - place.top);
    let left = place.left.min(screen.right - width).max(screen.left);
    let top = place.top.min(screen.bottom - height).max(screen.top);
    RECT { left, top, right: left + width, bottom: top + height }
}
