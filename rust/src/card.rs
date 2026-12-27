//! A piece of glass of its own, with the scene growing along its top edge or hanging from its bottom edge. Like the dock,
//! it has a window that shows it and that clicks go through, and an empty one that takes the mouse.
use crate::canvas::Canvas;
use crate::design::Theme;
use crate::graphics::{paint, paint_part, Graphics, Pen, Place, Style};
use crate::readable::hide_picture;
use crate::status_art::{hanging_edge, standing_edge, OVERHANG, ROOM_ABOVE, ROOM_BELOW};
use crate::view::milliseconds;
use windows::core::{h, w, Interface, Result, PCWSTR};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

#[derive(Clone, PartialEq)]
pub struct Frame {
    /// None without scenery.
    pub scene: Option<Theme>,
    pub scale: f32,
    /// How round the corners are, compared to those the person chose.
    pub rounding: f32,
    /// How large the pixels of the scenery on the edge are, in pixels of the screen.
    pub cell: i32,
    /// From the bottom edge, instead of standing on the top edge.
    pub hangs: bool,
    pub with_things: bool,
}

pub struct Card {
    graphics: Graphics,
    seen: HWND,
    /// Takes the mouse, and the keyboard if the card may have it.
    pub window: HWND,
    all: ContainerVisual,
    surface: Option<CompositionDrawingSurface>,
    body: Option<ContainerVisual>,
    glass: Option<ContainerVisual>,
    built: Option<(Frame, Style, (i32, i32))>,
    was_shown: bool,
    pub place: RECT,
    offset: (i32, i32), // How far it is pulled away from its place.
    pub is_shown: bool,
    _target: DesktopWindowTarget,
}

impl Card {
    /// The class of the window that takes the mouse has to be registered already.
    pub fn new(graphics: &Graphics, class: PCWSTR, takes_focus: bool) -> Result<Self> {
        unsafe extern "system" fn usual(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            hide_picture(window, message, w, l).unwrap_or_else(|| DefWindowProcW(window, message, w, l))
        }
        unsafe {
            let module = GetModuleHandleW(None)?;
            let picture_class = w!("Dockcraft card picture");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(usual),
                hInstance: module.into(),
                lpszClassName: picture_class,
                ..Default::default()
            });
            let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
            let quiet = if takes_focus { WINDOW_EX_STYLE(0) } else { WS_EX_NOACTIVATE };
            let window = CreateWindowExW(style | quiet, class, class, WS_POPUP, 0, 0, 0, 0, None, None, module, None)?;
            let seen = CreateWindowExW(
                style | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                picture_class,
                picture_class,
                WS_POPUP,
                0,
                0,
                0,
                0,
                window,
                None,
                module,
                None,
            )?;
            SetLayeredWindowAttributes(seen, COLORREF(0), 255, LWA_ALPHA)?;
            let yes = BOOL(1);
            DwmSetWindowAttribute(seen, DWMWA_USE_HOSTBACKDROPBRUSH, &yes as *const _ as _, 4)?;
            let target =
                graphics.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(seen, false)?;
            let root = graphics.compositor.CreateContainerVisual()?;
            let all = graphics.compositor.CreateContainerVisual()?;
            root.Children()?.InsertAtTop(&all)?;
            target.SetRoot(&root)?;
            Ok(Card {
                graphics: graphics.clone(),
                seen,
                window,
                all,
                surface: None,
                body: None,
                glass: None,
                built: None,
                was_shown: false,
                place: RECT::default(),
                offset: (0, 0),
                is_shown: false,
                _target: target,
            })
        }
    }

    pub fn size(&self) -> (i32, i32) {
        (self.place.right - self.place.left, self.place.bottom - self.place.top)
    }

    /// Moves it to this place on the screen. Returns whether it has to be drawn again.
    pub fn arrange(&mut self, place: RECT, frame: Frame) -> Result<bool> {
        let (width, height) = (place.right - place.left, place.bottom - place.top);
        let moved = place != std::mem::replace(&mut self.place, place);
        let wanted = Some((frame.clone(), self.graphics.style(), (width, height)));
        let changed = self.built != wanted;
        if changed {
            self.built = wanted;
            self.build(&frame, width, height)?;
        }
        if moved || changed {
            self.put_windows()?;
        }
        Ok(changed)
    }

    /// Shows it this far from its place.
    pub fn move_by(&mut self, offset: (i32, i32)) -> Result<()> {
        if offset == std::mem::replace(&mut self.offset, offset) {
            return Ok(());
        }
        self.put_windows()
    }

    fn put_windows(&self) -> Result<()> {
        let Some((frame, ..)) = &self.built else { return Ok(()) };
        let (above, below) =
            if frame.hangs { (0, (ROOM_BELOW - 1) * frame.cell) } else { (ROOM_ABOVE * frame.cell, 0) };
        let ((width, height), quietly) = (self.size(), SWP_NOACTIVATE | SWP_NOZORDER);
        let (left, top) = (self.place.left + self.offset.0, self.place.top + self.offset.1);
        unsafe {
            SetWindowPos(self.window, None, left, top, width, height, quietly)?;
            SetWindowPos(self.seen, None, left, top - above, width, above + height + below, quietly)
        }
    }

    fn build(&mut self, frame: &Frame, width: i32, height: i32) -> Result<()> {
        let compositor = self.graphics.compositor.clone();
        self.all.Children()?.RemoveAll()?;
        let body = compositor.CreateContainerVisual()?;
        let above = if frame.hangs { 0 } else { ROOM_ABOVE * frame.cell };
        body.SetOffset(Vector3 { X: 0.0, Y: above as f32, Z: 0.0 })?;
        self.all.Children()?.InsertAtTop(&body)?;
        (self.glass, self.body) = (None, Some(body.clone()));
        self.put_glass()?;
        let surface = self.graphics.surface(width as f32, height as f32)?;
        self.graphics.sprite(
            &body,
            &compositor.CreateSurfaceBrushWithSurface(&surface)?.cast()?,
            Place { x: 0.0, y: 0.0, width: width as f32, height: height as f32 },
        )?;
        self.surface = Some(surface);

        let Some(scene) = &frame.scene else { return Ok(()) };
        let mut edge = Canvas::new(width / frame.cell, if frame.hangs { ROOM_BELOW } else { ROOM_ABOVE + OVERHANG });
        if frame.hangs {
            hanging_edge(&mut edge, scene)
        } else {
            standing_edge(&mut edge, scene, frame.with_things)
        }
        let (edge_width, edge_height) = ((edge.width * frame.cell) as f32, (edge.height * frame.cell) as f32);
        let picture = self.graphics.surface(edge_width, edge_height)?;
        let whole = Place { x: 0.0, y: 0.0, width: edge_width, height: edge_height };
        paint(&picture, |pen| pen.picture(&edge.premultiplied(), edge.width, edge.height, whole, true))?;
        let at = Place {
            x: ((width as f32 - edge_width) / 2.0).round(),
            y: if frame.hangs { (height - frame.cell) as f32 } else { -above as f32 },
            ..whole
        };
        self.graphics.sprite(&body, &compositor.CreateSurfaceBrushWithSurface(&picture)?.cast()?, at)?;
        Ok(())
    }

    fn put_glass(&mut self) -> Result<()> {
        let (Some(body), Some((frame, style, (width, height)))) = (&self.body, self.built.clone()) else {
            return Ok(());
        };
        let glass = self.graphics.glass_with_corners(
            width as f32,
            height as f32,
            frame.scale,
            style.radius * frame.rounding,
        )?;
        if let Some(old) = self.glass.replace(glass.clone()) {
            body.Children()?.Remove(&old)?;
        }
        body.Children()?.InsertAtBottom(&glass)
    }

    /// Draws what is on the glass, in pixels from its top left corner.
    pub fn draw(&self, draw: impl FnOnce(&Pen) -> Result<()>) -> Result<()> {
        self.surface.as_ref().map_or(Ok(()), |surface| paint(surface, draw))
    }

    /// Draws only this place again. All that is there has to be drawn, but nothing outside of it changes.
    pub fn draw_part(&self, place: Place, draw: impl FnOnce(&Pen) -> Result<()>) -> Result<()> {
        let part = RECT {
            left: place.x as i32,
            top: place.y as i32,
            right: (place.x + place.width).ceil() as i32,
            bottom: (place.y + place.height).ceil() as i32,
        };
        self.surface.as_ref().map_or(Ok(()), |surface| paint_part(surface, Some(part), draw))
    }

    pub fn show(&mut self) -> Result<()> {
        if std::mem::replace(&mut self.is_shown, true) {
            return Ok(());
        }
        self.show_windows(SW_SHOWNOACTIVATE);
        if std::mem::replace(&mut self.was_shown, true) {
            Ok(())
        } else {
            self.put_glass()
        } // Glass that is made before the window shows stays dull.
    }

    pub fn hide(&mut self) {
        if std::mem::take(&mut self.is_shown) {
            self.show_windows(SW_HIDE);
        }
    }

    fn show_windows(&self, how: SHOW_WINDOW_CMD) {
        for window in [self.window, self.seen] {
            let _ = unsafe { ShowWindow(window, how) };
        }
    }

    /// Lets it fade in while it slides this many pixels to its place.
    pub fn come_in(&self, from_below: f32) -> Result<()> {
        let compositor = &self.graphics.compositor;
        let gently =
            compositor.CreateCubicBezierEasingFunction(Vector2 { X: 0.1, Y: 0.9 }, Vector2 { X: 0.2, Y: 1.0 })?;
        for (what, from, to) in [(h!("Opacity"), 0.0, 1.0), (h!("Offset.Y"), from_below, 0.0)] {
            let change = compositor.CreateScalarKeyFrameAnimation()?;
            change.InsertKeyFrame(0.0, from)?;
            change.InsertKeyFrameWithEasingFunction(1.0, to, &gently)?;
            change.SetDuration(milliseconds(180))?;
            self.all.StartAnimation(what, &change)?;
        }
        Ok(())
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.window) }; // The one that shows it belongs to this one, and goes too.
    }
}
