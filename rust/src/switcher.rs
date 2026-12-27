//! The dock's own Alt+Tab. Switching never waits for what is on the screen, and a quick tap shows nothing at all.
use crate::design::Theme;
use crate::graphics::{color, paint, Graphics, Place};
use crate::input::{self, animates};
use crate::readable::{on_screen, Role, Thing};
use crate::switch_scene::{Sign, SwitchScene, SCREEN_WIDTH};
use crate::windows_list::{app_windows, Window};
use std::cell::RefCell;
use windows::core::{w, Interface, Result};
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_MENU};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{CompositionDrawingSurface, ContainerVisual, SpriteVisual};

const QUICK_TAP: u32 = 120;
const SHADE: u32 = 0x8c0c101c;

// The windows used last, the last one first. The order they are stacked in is not enough, because windows that stay on
// top come first there and minimized ones last.
thread_local!(static USED: RefCell<Vec<Window>> = const { RefCell::new(vec![]) });

fn use_window(window: Window) {
    USED.with_borrow_mut(|used| {
        used.retain(|known| *known != window);
        used.insert(0, window);
    });
}

unsafe extern "system" fn on_front_changed(_: HWINEVENTHOOK, _: u32, window: HWND, _: i32, _: i32, _: u32, _: u32) {
    use_window(Window(window.0 as isize));
}

/// Starts remembering which windows are used. The thread needs to handle its messages.
fn remember_windows() {
    unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(on_front_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    use_window(Window::foreground());
}

fn recent_windows() -> Vec<Window> {
    let open = app_windows();
    USED.with_borrow_mut(|used| {
        used.retain(|window| open.contains(window));
        used.iter().copied().chain(open.iter().copied().filter(|window| !used.contains(window))).collect()
    })
}

/// A live picture of another window. Windows draws it on top of everything else in the window that shows it.
struct LivePicture {
    thumbnail: isize,
    width: f32,
    height: f32,
}

impl LivePicture {
    /// Some minimized windows have no picture, or only a title bar.
    fn new(target: HWND, window: Window) -> Option<Self> {
        unsafe {
            let thumbnail = DwmRegisterThumbnail(target, window.handle()).ok()?;
            let size = DwmQueryThumbnailSourceSize(thumbnail).unwrap_or_default();
            let picture = LivePicture { thumbnail, width: size.cx as f32, height: size.cy as f32 };
            (size.cy >= 60 && !window.is_minimized()).then_some(picture)
        }
    }

    /// Fits the picture inside this place, in pixels from the target's top left corner.
    fn show(&self, place: Place, opacity: f32) {
        let scale = (place.width / self.width).min(place.height / self.height);
        let (width, height) = (self.width * scale, self.height * scale);
        let (left, top) = (place.x + (place.width - width) / 2.0, place.y + (place.height - height) / 2.0);
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE,
            rcDestination: RECT {
                left: left.round() as i32,
                top: top.round() as i32,
                right: (left + width).round() as i32,
                bottom: (top + height).round() as i32,
            },
            opacity: (255.0 * opacity) as u8,
            fVisible: BOOL(1),
            ..Default::default()
        };
        let _ = unsafe { DwmUpdateThumbnailProperties(self.thumbnail, &properties) };
        // Fails if the window has just closed.
    }
}

impl Drop for LivePicture {
    fn drop(&mut self) {
        let _ = unsafe { DwmUnregisterThumbnail(self.thumbnail) };
    }
}

/// The part that exists only while the switcher is on the screen.
struct Shown {
    scene: SwitchScene,
    pictures: Vec<Option<LivePicture>>,
    surface: CompositionDrawingSurface,
    zoom: f32,
}

pub struct Switcher {
    pub window: HWND,
    graphics: Graphics,
    root: ContainerVisual,
    shade: SpriteVisual,
    content: SpriteVisual,
    _target: DesktopWindowTarget,
    timers: (HWND, usize, usize), // The first one ends a quick tap, the other one watches Alt.
    signs: Vec<Sign>,
    chosen: usize,
    shown: Option<Shown>,
    moves: bool,
    mouse: Option<(i32, i32)>,
}

impl Switcher {
    pub fn new(
        graphics: &Graphics,
        owner: HWND,
        procedure: WNDPROC,
        timers: (HWND, usize, usize),
        is_test: bool,
    ) -> Result<Self> {
        unsafe {
            if !is_test {
                remember_windows();
            }
            let module = GetModuleHandleW(None)?;
            let class = w!("Dockcraft switcher");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: procedure,
                hInstance: module.into(),
                lpszClassName: class,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            });
            let window = CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                class,
                WS_POPUP,
                0,
                0,
                0,
                0,
                owner,
                None,
                module,
                None,
            )?;
            SetPropW(window, w!("NonRudeHWND"), HANDLE(1 as _))?; // Else Windows could take it for a full screen app.
            let compositor = &graphics.compositor;
            let target = compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(window, false)?;
            let (root, shade, content) = (
                compositor.CreateContainerVisual()?,
                compositor.CreateSpriteVisual()?,
                compositor.CreateSpriteVisual()?,
            );
            shade.SetBrush(&compositor.CreateColorBrushWithColor(color(SHADE))?)?;
            root.Children()?.InsertAtTop(&shade)?;
            root.Children()?.InsertAtTop(&content)?;
            target.SetRoot(&root)?;
            Ok(Switcher {
                window,
                graphics: graphics.clone(),
                root,
                shade,
                content,
                _target: target,
                timers,
                signs: vec![],
                chosen: 0,
                shown: None,
                moves: false,
                mouse: None,
            })
        }
    }

    pub fn is_open(&self) -> bool {
        !self.signs.is_empty()
    }

    pub fn is_shown(&self) -> bool {
        self.shown.is_some()
    }

    pub fn is_moving(&self) -> bool {
        self.moves
    }

    pub fn chosen(&self) -> usize {
        self.chosen
    }

    /// Where a sign is, in pixels, with its picture.
    pub fn sign_place(&self, i: usize) -> Option<(Place, Place)> {
        let shown = self.shown.as_ref()?;
        let sign = shown.scene.signs.get(i)?;
        Some((sign.place.scaled(shown.zoom), sign.picture.scaled(shown.zoom)))
    }

    /// Moves the choice on, or back if negative. The first step opens the switcher.
    pub fn go(&mut self, by: isize, front: Window, windows: impl FnOnce(&[Window]) -> Vec<Sign>) {
        let mut from = self.chosen as isize;
        if !self.is_open() {
            self.signs = windows(&recent_windows());
            let Some(first) = self.signs.first() else { return };
            // From the desktop, the first step goes to the last used window instead of the one before it.
            from = if by > 0 && first.window != front { -1 } else { 0 };
            unsafe {
                SetTimer(self.timers.0, self.timers.1, QUICK_TAP, None);
                SetTimer(self.timers.0, self.timers.2, 100, None);
            }
        }
        self.choose((from + by).rem_euclid(self.signs.len() as isize) as usize);
    }

    fn choose(&mut self, index: usize) {
        self.chosen = index;
        if let Some(shown) = &mut self.shown {
            shown.scene.choose(index);
            self.moves = true;
        }
    }

    /// Shows it on this part of the screen, if the keys are still held after a quick tap.
    pub fn reveal(&mut self, screen: RECT, theme: &Theme) -> Result<()> {
        let _ = unsafe { KillTimer(self.timers.0, self.timers.1) };
        if !self.is_open() || self.is_shown() {
            return Ok(());
        }
        let (width, height) = (screen.right - screen.left, screen.bottom - screen.top - 1);
        // A window as large as the screen makes Windows think that an app went full screen, so it is one pixel short.
        unsafe { SetWindowPos(self.window, HWND_TOPMOST, screen.left, screen.top, width, height, SWP_NOACTIVATE)? };
        let pictures: Vec<Option<LivePicture>> =
            self.signs.iter().map(|sign| LivePicture::new(self.window, sign.window)).collect();
        for (sign, picture) in self.signs.iter_mut().zip(&pictures) {
            sign.has_picture = picture.is_some();
        }
        let zoom = width as f32 / SCREEN_WIDTH;
        let size = Vector2 { X: width as f32, Y: height as f32 };
        let surface = self.graphics.surface(size.X, size.Y)?;
        self.content.SetBrush(&self.graphics.compositor.CreateSurfaceBrushWithSurface(&surface)?)?;
        for visual in [&self.shade, &self.content] {
            visual.SetSize(size)?;
        }
        let scene = SwitchScene::new(theme, self.signs.clone(), self.chosen, height as f32 / zoom);
        self.shown = Some(Shown { scene, pictures, surface, zoom });
        (self.moves, self.mouse) = (true, None);
        self.step(1.0 / 60.0)?;
        let _ = unsafe { ShowWindow(self.window, SW_SHOWNOACTIVATE) };
        Ok(())
    }

    /// Moves it on. Returns whether it still moves.
    pub fn step(&mut self, seconds: f64) -> Result<bool> {
        let Some(shown) = self.shown.as_mut().filter(|_| self.moves) else { return Ok(false) };
        let Shown { scene, pictures, surface, zoom } = shown;
        self.moves = scene.advance(seconds as f32, animates());
        paint(surface, |pen| pen.enlarged(*zoom, |pen| scene.draw(pen, &self.graphics)))?;
        self.root.SetOpacity(scene.presence)?;
        for (sign, picture) in scene.signs.iter().zip(pictures) {
            if let Some(picture) = picture {
                picture.show(sign.picture.scaled(*zoom), scene.presence * sign.light);
            }
        }
        Ok(self.moves)
    }

    /// Closes it. Returns the chosen window.
    pub fn finish(&mut self) -> Result<Option<Window>> {
        let chosen = self.signs.get(self.chosen).map(|sign| sign.window);
        unsafe {
            let _ = (KillTimer(self.timers.0, self.timers.1), KillTimer(self.timers.0, self.timers.2));
        }
        self.signs.clear();
        self.moves = false;
        if self.shown.take().is_some() {
            let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
            self.content.SetBrush(None)?; // Frees the picture, which is as large as the screen.
        }
        Ok(chosen)
    }

    fn sign_at(&self, (x, y): (i32, i32)) -> Option<usize> {
        let shown = self.shown.as_ref()?;
        shown.scene.sign_at(x as f32 / shown.zoom, y as f32 / shown.zoom)
    }

    pub fn mouse_moved(&mut self, at: (i32, i32)) {
        // It is also told about the mouse when the window appears under it.
        let moved = self.mouse.replace(at).is_some_and(|before| before != at);
        if moved && self.shown.as_ref().is_some_and(|shown| shown.scene.pointing_chooses()) {
            if let Some(i) = self.sign_at(at).filter(|i| *i != self.chosen) {
                self.choose(i);
            }
        }
    }

    /// Returns whether a window was clicked, which then is the chosen one.
    pub fn click(&mut self, at: (i32, i32)) -> bool {
        self.sign_at(at).is_some_and(|i| self.take(i))
    }

    /// Chooses this one, if it is there.
    pub fn take(&mut self, i: usize) -> bool {
        let is_there = i < self.signs.len();
        if is_there {
            self.chosen = i;
        }
        is_there
    }

    /// For screen readers: the windows by their titles.
    pub fn things(&self) -> Vec<Thing> {
        let place = |i| self.sign_place(i).map_or(RECT::default(), |(place, _)| on_screen(self.window, place));
        let all = self.signs.iter().enumerate();
        all.map(|(i, sign)| {
            let is_chosen = i == self.chosen;
            Thing::new(i, &sign.title, Role::Choice(is_chosen), place(i)).focused(is_chosen)
        })
        .collect()
    }
}

/// Windows can swallow the release of Alt, for example when it asks for permission.
pub fn is_alt_down() -> bool {
    unsafe { GetAsyncKeyState(VK_MENU.0 as i32) < 0 }
}

/// Goes to a window, also if it was minimized.
pub fn go_to(window: Window) {
    window.bring_up();
    input::take_focus(window.handle());
}
