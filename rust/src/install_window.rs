//! The small window that installs or removes the dock.
use crate::card::{Card, Frame};
use crate::customize::draw_switch;
use crate::graphics::{Font, Graphics, Pen, Place, LIGHT};
use crate::input;
use crate::install::Places;
use crate::look::Look;
use crate::readable::{self, on_screen, Role, Thing};
use crate::scene::SceneKind;
use std::cell::RefCell;
use std::process::Command;
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: PCWSTR = w!("Dockcraft installer");
const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 236.0;
const LEFT: f32 = 28.0;
const ROOM: f32 = WIDTH - 2.0 * LEFT;
const FAINT: u32 = 0xC8F2F2F5;
const DARK: u32 = 0xFF1B1C1E;
const GO: Place = Place { x: WIDTH - LEFT - 112.0, y: HEIGHT - 58.0, width: 112.0, height: 36.0 };
const LEAVE: Place = Place { x: WIDTH - LEFT - 112.0 - 8.0 - 96.0, y: HEIGHT - 58.0, width: 96.0, height: 36.0 };
const SWITCH: Place = Place { x: LEFT, y: 118.0, width: ROOM, height: 42.0 };

#[derive(Clone, Copy, PartialEq)]
pub enum Job {
    Install(&'static [u8]),
    Remove,
}

#[derive(Clone, PartialEq)]
enum Step {
    Ask,
    Done,
    Failed(String),
}

#[derive(Clone, Copy, PartialEq)]
enum What {
    Go,
    Leave,
    Switch,
}

struct Installer {
    card: Card,
    graphics: Graphics,
    scale: f32,
    job: Job,
    places: Places,
    is_test: bool,
    step: Step,
    with_settings: bool,
    hovered: Option<What>,
    focused: Option<What>,
}

thread_local!(static INSTALLER: RefCell<Option<Installer>> = const { RefCell::new(None) });

/// Shows the window in the middle of this part of the screen until it is closed. A test starts nothing at the end.
pub fn run(job: Job, places: Places, area: RECT, scale: f32, is_test: bool) -> Result<()> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: module.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let graphics = Graphics::new(Look::default().style())?;
        let mut card = Card::new(&graphics, CLASS, true)?;
        let (width, height) = ((WIDTH * scale).round() as i32, (HEIGHT * scale).round() as i32);
        let (left, top) = ((area.left + area.right - width) / 2, (area.top + area.bottom - height) / 2);
        let frame = Frame {
            scene: Some(SceneKind::Snow.into()),
            scale,
            rounding: 1.0,
            cell: (3.0 * scale).round() as i32,
            hangs: false,
            with_things: true,
        };
        card.arrange(RECT { left, top, right: left + width, bottom: top + height }, frame)?;
        card.show()?;
        let window = card.window;
        let installer = Installer {
            card,
            graphics,
            scale,
            job,
            places,
            is_test,
            step: Step::Ask,
            with_settings: false,
            hovered: None,
            focused: None,
        };
        installer.draw()?;
        INSTALLER.with(|cell| *cell.borrow_mut() = Some(installer));
        // Only now, because tests take it as the sign that the window listens.
        let _ =
            SetWindowTextW(window, if job == Job::Remove { w!("Remove Dockcraft") } else { w!("Install Dockcraft") });
        if !is_test {
            input::take_focus(window);
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).into() {
            DispatchMessageW(&message);
        }
        INSTALLER.with(|cell| cell.borrow_mut().take());
    }
    Ok(())
}

impl Installer {
    fn parts(&self) -> Vec<(What, Place)> {
        match (&self.step, self.job) {
            (Step::Ask, Job::Remove) => vec![(What::Switch, SWITCH), (What::Leave, LEAVE), (What::Go, GO)],
            (Step::Ask, _) => vec![(What::Leave, LEAVE), (What::Go, GO)],
            _ => vec![(What::Leave, GO)],
        }
    }

    fn part_at(&self, x: i32, y: i32) -> Option<What> {
        self.parts()
            .into_iter()
            .find(|(_, place)| place.contains(x as f32 / self.scale, y as f32 / self.scale))
            .map(|(what, _)| what)
    }

    /// Returns whether the window is done.
    fn choose(&mut self, what: What) -> bool {
        match (what, self.job) {
            (What::Leave, _) => return true,
            (What::Switch, _) => self.with_settings ^= true,
            (What::Go, Job::Install(program)) => match self.places.install(program) {
                Ok(()) => {
                    if !self.is_test {
                        let _ = Command::new(self.places.program()).current_dir(&self.places.folder).spawn();
                        // It opens the setup for someone new.
                    }
                    return true;
                }
                Err(problem) => self.step = Step::Failed(problem.message()),
            },
            (What::Go, Job::Remove) => {
                self.focused = None;
                self.step = self
                    .places
                    .remove(self.with_settings)
                    .map_or_else(|problem| Step::Failed(problem.message()), |_| Step::Done);
            }
        }
        false
    }

    fn key(&mut self, key: VIRTUAL_KEY, shift: bool) -> bool {
        let parts = self.parts();
        match key {
            VK_ESCAPE => return true,
            VK_TAB => {
                let at = self.focused.and_then(|what| parts.iter().position(|(part, _)| *part == what));
                let next = at.map_or(if shift { parts.len() - 1 } else { 0 }, |i| {
                    (i + if shift { parts.len() - 1 } else { 1 }) % parts.len()
                });
                self.focused = Some(parts[next].0);
            }
            VK_RETURN | VK_SPACE => {
                // Removing needs a choice, so Enter alone doesn't do it.
                let usual = if self.job == Job::Remove && self.step == Step::Ask {
                    None
                } else {
                    parts.last().map(|(what, _)| *what)
                };
                return self.focused.or(usual).is_some_and(|what| self.choose(what));
            }
            _ => (),
        }
        false
    }

    fn words(&self) -> (&'static str, String) {
        match (&self.step, self.job) {
            (Step::Ask, Job::Install(_)) => ("Install Dockcraft", "A glass dock with pixel scenery for your desktop. It is installed for you only and needs no administrator. You can remove it in Settings, under Apps.".into()),
            (Step::Ask, Job::Remove) => ("Remove Dockcraft?", "The dock closes and Windows gets its taskbar and keys back.".into()),
            (Step::Done, _) => ("Dockcraft is removed", if self.with_settings { "Your settings are gone too.".into() } else { "Your settings are still there if you install it again.".into() }),
            (Step::Failed(problem), Job::Install(_)) => ("It could not be installed", problem.clone()),
            (Step::Failed(problem), Job::Remove) => ("It could not be removed", problem.clone()),
        }
    }

    fn name(&self, what: What) -> &'static str {
        match (what, &self.step, self.job) {
            (What::Switch, ..) => "Also delete my settings and notes",
            (What::Go, _, Job::Remove) => "Remove",
            (What::Go, ..) => "Install",
            (What::Leave, Step::Ask, _) => "Cancel",
            (What::Leave, ..) => "Close",
        }
    }

    /// For screen readers: the buttons by their numbers, then the text.
    fn things(&self) -> Vec<Thing> {
        let at = |place: Place| on_screen(self.card.window, place.scaled(self.scale));
        let mut all: Vec<Thing> = (self.parts().into_iter().enumerate())
            .map(|(i, (what, place))| {
                let role = if what == What::Switch { Role::Switch(self.with_settings) } else { Role::Button };
                Thing::new(i, self.name(what), role, at(place)).focused(self.focused == Some(what))
            })
            .collect();
        let (title, about) = self.words();
        let place = at(Place { x: LEFT, y: 26.0, width: ROOM, height: SWITCH.y - 26.0 });
        all.push(Thing::new(all.len(), format!("{title}\n{about}"), Role::Text, place));
        all
    }

    fn draw(&self) -> Result<()> {
        let (scale, accent) = (self.scale, self.graphics.style().accent);
        let px = |place: Place| {
            let at = |v: f32| (v * scale).round();
            Place { x: at(place.x), y: at(place.y), width: at(place.width), height: at(place.height) }
        };
        self.card.draw(|pen: &Pen| {
            let (title, about) = self.words();
            pen.text(
                &self.graphics.text(title, Font::Bold, 20.0 * scale, ROOM * scale)?,
                (LEFT * scale).round(),
                (26.0 * scale).round(),
                LIGHT,
            )?;
            pen.text(
                &self.graphics.wrapped(&about, Font::Text, 13.0 * scale, ROOM * scale)?,
                (LEFT * scale).round(),
                (62.0 * scale).round(),
                FAINT,
            )?;
            for (what, place) in self.parts() {
                let (whole, is_hovered) = (px(place), self.hovered == Some(what));
                let middle = |height: f32| (whole.y + (whole.height - height) / 2.0).round();
                if what == What::Switch {
                    pen.fill(whole, 8.0 * scale, if is_hovered { 0x2EFFFFFF } else { 0x1AFFFFFF })?;
                    let name = self.graphics.text(self.name(what), Font::Text, 13.0 * scale, ROOM * scale)?;
                    pen.text(&name, whole.x + (14.0 * scale).round(), middle(name.height), LIGHT)?;
                    draw_switch(pen, place, scale, self.with_settings, accent)?;
                } else {
                    let is_main = place == GO;
                    pen.fill(
                        whole,
                        8.0 * scale,
                        match (is_main, is_hovered) {
                            (true, true) => LIGHT,
                            (true, false) => accent,
                            (false, true) => 0x3CFFFFFF,
                            _ => 0x24FFFFFF,
                        },
                    )?;
                    let name = self.graphics.text(self.name(what), Font::Bold, 13.0 * scale, whole.width)?;
                    pen.text(
                        &name,
                        (whole.x + (whole.width - name.width) / 2.0).round(),
                        middle(name.height),
                        if is_main { DARK } else { LIGHT },
                    )?;
                }
                if self.focused == Some(what) {
                    pen.outline(
                        px(Place {
                            x: place.x - 3.0,
                            y: place.y - 3.0,
                            width: place.width + 6.0,
                            height: place.height + 6.0,
                        }),
                        10.0 * scale,
                        (1.5 * scale).round(),
                        LIGHT,
                    )?;
                }
            }
            Ok(())
        })
    }
}

fn things_in(window: HWND) -> Option<Vec<Thing>> {
    INSTALLER.with(|cell| {
        cell.try_borrow().ok()?.as_ref().filter(|installer| installer.card.window == window).map(Installer::things)
    })
}

extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(answer) = readable::answer(window, message, w, l, things_in) {
        return answer;
    }
    let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
    let is_done = INSTALLER.with(|cell| {
        let mut cell = cell.try_borrow_mut().ok()?;
        let installer = cell.as_mut()?;
        let is_done = match message {
            WM_MOUSEMOVE | WM_MOUSELEAVE => {
                let over = if message == WM_MOUSEMOVE { installer.part_at(x, y) } else { None };
                if over == installer.hovered {
                    return Some(false);
                }
                installer.hovered = over;
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: window,
                    dwHoverTime: 0,
                };
                let _ = unsafe { TrackMouseEvent(&mut track) };
                false
            }
            WM_LBUTTONUP => installer.part_at(x, y).is_some_and(|what| installer.choose(what)),
            WM_KEYDOWN => installer.key(VIRTUAL_KEY(w.0 as u16), unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0),
            readable::USE => {
                let what = installer.parts().get(w.0).map(|(what, _)| *what);
                what.is_some_and(|what| installer.choose(what))
            }
            WM_CLOSE => true,
            _ => return None,
        };
        let _ = installer.draw(); // Its buttons still work if a picture is lost.
        Some(is_done)
    });
    match is_done {
        Some(is_done) => {
            if matches!(message, WM_KEYDOWN | readable::USE) {
                readable::follow_focus(window, things_in);
            }
            if is_done {
                unsafe { PostQuitMessage(0) };
            }
            LRESULT(0)
        }
        None => unsafe { DefWindowProcW(window, message, w, l) },
    }
}
const WM_MOUSELEAVE: u32 = windows::Win32::UI::Controls::WM_MOUSELEAVE;
