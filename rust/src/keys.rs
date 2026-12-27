//! Opens the dock's Start panel when the Windows key is pressed on its own, and its switcher for Alt+Tab. Shortcuts such
//! as Win+E keep working. Windows offers no other way than to be asked about every key, so this only compares each one
//! with the few it needs and stores nothing. If the dock isn't running or hangs, the keys do what Windows does with them.
use crate::input::{self, OWN_INPUT, UNUSED_KEY};
use crate::windows_list::Window;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::thread;
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// What the dock allows right now. It has to say so again and again, else it has stopped answering.
#[derive(Default)]
pub struct Allowed {
    pub start: AtomicBool,
    pub switcher: AtomicBool,
    last_word: AtomicU32,
}

impl Allowed {
    pub fn update(&self, start: bool, switcher: bool) {
        self.start.store(start, Relaxed);
        self.switcher.store(switcher, Relaxed);
        self.last_word.store(unsafe { GetTickCount() }, Relaxed);
    }

    fn is_responding(&self) -> bool {
        unsafe { GetTickCount() }.wrapping_sub(self.last_word.load(Relaxed)) < 1500
    }
}

/// The messages that the dock's window gets.
#[derive(Clone, Copy)]
pub struct Messages {
    pub start: u32,
    /// With how many windows to go on: 1 or -1.
    pub step: u32,
    /// With 1 to go to the chosen window, or 0 to stay.
    pub finish: u32,
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Told {
    Start,
    Open,
    Step(isize),
    Finish(bool),
}

/// Knows which of the needed keys are down.
#[derive(Default)]
struct Keys {
    kept: Vec<VIRTUAL_KEY>,
    switching: bool,
    windows_down: bool,
    alone: bool,
}

struct Key {
    key: VIRTUAL_KEY,
    released: bool,
    /// Whether it was down already, so that this only repeats it.
    held: bool,
    alt: bool,
    shift: bool,
    control: bool,
}

impl Keys {
    /// Returns whether to keep the key from Windows and the apps, and what to tell the dock.
    fn press(&mut self, key: &Key, can_open_start: bool, can_switch: bool) -> (bool, Vec<Told>) {
        let mut told = vec![];
        if !key.released && !key.held {
            self.forget(key.key);
        }
        if self.keeps(key, can_switch, &mut told) {
            self.alone = false;
            return (true, told);
        }
        let is_windows_key = matches!(key.key, VK_LWIN | VK_RWIN);
        if !key.released {
            if !is_windows_key {
                self.alone = false;
            } else if !self.windows_down {
                (self.windows_down, self.alone) = (true, !(key.alt || key.shift || key.control));
            }
        } else if is_windows_key {
            self.windows_down = false;
            if self.alone && can_open_start {
                told.push(Told::Start);
            }
        }
        (false, told)
    }

    /// On the lock screen and for administrators' windows, keys are let go without anyone hearing of it.
    fn forget(&mut self, key: VIRTUAL_KEY) {
        self.kept.retain(|kept| *kept != key);
        match key {
            VK_LWIN | VK_RWIN => self.windows_down = false,
            VK_MENU | VK_LMENU | VK_RMENU => self.switching = false,
            _ => (),
        }
    }

    fn is_idle(&self) -> bool {
        self.kept.is_empty() && !self.switching && !self.windows_down
    }

    /// Ctrl+Alt+Tab stays with Windows.
    fn keeps(&mut self, key: &Key, can_switch: bool, told: &mut Vec<Told>) -> bool {
        if key.released {
            if self.switching && matches!(key.key, VK_MENU | VK_LMENU | VK_RMENU) {
                self.switching = false;
                told.push(Told::Finish(true));
            }
            let was_kept = self.kept.contains(&key.key);
            self.kept.retain(|kept| *kept != key.key);
            return was_kept;
        }
        if !key.alt {
            return false;
        }
        let by = match key.key {
            VK_TAB if !key.control => {
                if key.shift {
                    -1
                } else {
                    1
                }
            }
            VK_LEFT | VK_UP if self.switching => -1,
            VK_RIGHT | VK_DOWN if self.switching => 1,
            _ => 0,
        };
        if by != 0 && (self.switching || can_switch) {
            if !self.switching {
                told.push(Told::Open);
            }
            self.switching = true;
            told.push(Told::Step(by));
        } else if key.key == VK_ESCAPE && self.switching {
            self.switching = false;
            told.push(Told::Finish(false));
        } else {
            return false;
        }
        if !self.kept.contains(&key.key) {
            self.kept.push(key.key);
        }
        true
    }
}

/// Windows stops asking a program that was too slow a few times, for example right after sleep, and doesn't tell it.
const ASK_AGAIN: u32 = 30_000;

struct Listener {
    keys: Keys,
    dock: Window,
    messages: Messages,
    allowed: Arc<Allowed>,
}

thread_local!(static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) });

/// Listens on a thread of its own, for as long as the dock runs. Every key press waits for it, so it is a quick one.
pub fn listen(dock: Window, messages: Messages, allowed: Arc<Allowed>) {
    thread::spawn(move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        LISTENER.set(Some(Listener { keys: Keys::default(), dock, messages, allowed }));
        // If Windows refuses, the keys just keep their usual meaning.
        let hook = || SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), GetModuleHandleW(None).unwrap_or_default(), 0);
        let mut current = hook();
        SetTimer(None, 0, ASK_AGAIN, None);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let is_idle = LISTENER.with_borrow(|listener| listener.as_ref().is_some_and(|l| l.keys.is_idle()));
            if message.message == WM_TIMER && is_idle {
                if let Ok(old) = std::mem::replace(&mut current, hook()) {
                    let _ = UnhookWindowsHookEx(old); // It fails if Windows had dropped it.
                }
            }
        }
    });
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let info = &*(l.0 as *const KBDLLHOOKSTRUCT);
    if code == HC_ACTION as i32 && info.dwExtraInfo != OWN_INPUT {
        let is_down = |key: VIRTUAL_KEY| GetAsyncKeyState(key.0 as i32) < 0;
        let key = Key {
            key: VIRTUAL_KEY(info.vkCode as u16),
            released: info.flags.contains(LLKHF_UP),
            held: is_down(VIRTUAL_KEY(info.vkCode as u16)), // Windows only updates this afterwards.
            alt: info.flags.contains(LLKHF_ALTDOWN),
            shift: is_down(VK_SHIFT),
            control: is_down(VK_CONTROL),
        };
        // It isn't borrowed twice: pressing the unused key below calls this again, but only after this is done with it.
        let kept = LISTENER.with(|listener| {
            let mut listener = listener.try_borrow_mut().ok()?;
            let Listener { keys, dock, messages, allowed } = listener.as_mut()?;
            let can = |what: &AtomicBool| what.load(Relaxed) && allowed.is_responding();
            let (kept, told) = keys.press(&key, can(&allowed.start), can(&allowed.switcher));
            Some((kept, told, *dock, *messages))
        });
        if let Some((kept, told, dock, messages)) = kept {
            for told in told {
                let tell = |message, w| {
                    let _ = PostMessageW(dock.handle(), message, WPARAM(w), None);
                };
                match told {
                    // Windows then takes it for a shortcut, and leaves its own Start menu closed.
                    Told::Start => {
                        input::press(&[UNUSED_KEY]);
                        tell(messages.start, 0)
                    }
                    // Else the app takes Alt for a press on its own, and opens its menu.
                    Told::Open => input::press(&[UNUSED_KEY]),
                    Told::Step(by) => tell(messages.step, by as usize),
                    Told::Finish(go) => tell(messages.finish, go as usize),
                }
            }
            if kept {
                return LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, code, w, l)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn down(key: VIRTUAL_KEY, alt: bool) -> Key {
        Key { key, released: false, held: false, alt, shift: false, control: false }
    }

    fn up(key: VIRTUAL_KEY, alt: bool) -> Key {
        Key { released: true, ..down(key, alt) }
    }

    #[test]
    fn the_windows_key_alone_opens_the_panel() {
        let mut keys = Keys::default();
        assert_eq!(keys.press(&down(VK_LWIN, false), true, true), (false, vec![]));
        assert_eq!(keys.press(&Key { held: true, ..down(VK_LWIN, false) }, true, true), (false, vec![]), "it repeats");
        assert_eq!(keys.press(&up(VK_LWIN, false), true, true), (false, vec![Told::Start]));
        for (first, then) in [(VK_LWIN, VK_E), (VK_RWIN, VK_TAB)] {
            keys.press(&down(first, false), true, true);
            assert_eq!(keys.press(&down(then, false), true, true), (false, vec![]));
            keys.press(&up(then, false), true, true);
            assert_eq!(keys.press(&up(first, false), true, true), (false, vec![]), "a shortcut");
        }
        keys.press(&Key { control: true, ..down(VK_LWIN, false) }, true, true);
        assert_eq!(keys.press(&up(VK_LWIN, false), true, true), (false, vec![]));
        keys.press(&down(VK_LWIN, false), false, true);
        assert_eq!(keys.press(&up(VK_LWIN, false), false, true), (false, vec![]), "turned off");
    }

    #[test]
    fn forgets_keys_that_were_let_go_on_the_lock_screen() {
        let mut keys = Keys::default();
        keys.press(&down(VK_LWIN, false), true, true);
        keys.press(&down(VK_L, false), true, true); // Windows locks, and the dock doesn't hear of the rest.
        assert!(!keys.is_idle());
        keys.press(&down(VK_LWIN, false), true, true);
        assert_eq!(keys.press(&up(VK_LWIN, false), true, true), (false, vec![Told::Start]));

        keys.press(&down(VK_TAB, true), true, true);
        keys.press(&down(VK_LMENU, true), true, true);
        assert_eq!(keys.press(&down(VK_LEFT, true), true, true), (false, vec![]), "the switcher is long gone");
        assert_eq!(keys.press(&down(VK_TAB, false), true, true), (false, vec![]));
        assert_eq!(keys.press(&up(VK_TAB, false), true, true), (false, vec![]), "the app got its press too");
        assert!(keys.is_idle());
    }

    #[test]
    fn alt_tab_goes_through_the_windows() {
        let mut keys = Keys::default();
        assert_eq!(keys.press(&down(VK_LMENU, true), true, true), (false, vec![]));
        assert_eq!(
            keys.press(&down(VK_LEFT, true), true, true),
            (false, vec![]),
            "Alt+Left belongs to the app until then"
        );
        assert_eq!(keys.press(&down(VK_TAB, true), true, true), (true, vec![Told::Open, Told::Step(1)]));
        assert_eq!(keys.press(&up(VK_TAB, true), true, true), (true, vec![]));
        assert_eq!(keys.press(&Key { shift: true, ..down(VK_TAB, true) }, true, false), (true, vec![Told::Step(-1)]));
        assert_eq!(keys.press(&down(VK_RIGHT, true), true, true), (true, vec![Told::Step(1)]));
        assert_eq!(keys.press(&up(VK_LMENU, false), true, true), (false, vec![Told::Finish(true)]));
        assert_eq!(keys.press(&up(VK_RIGHT, false), true, true), (true, vec![]), "its press was kept too");
    }

    #[test]
    fn escape_cancels_and_control_or_off_leaves_it_to_windows() {
        let mut keys = Keys::default();
        keys.press(&down(VK_TAB, true), true, true);
        assert_eq!(keys.press(&down(VK_ESCAPE, true), true, true), (true, vec![Told::Finish(false)]));
        keys.press(&up(VK_ESCAPE, true), true, true);
        assert_eq!(keys.press(&up(VK_LMENU, false), true, true), (false, vec![]));
        assert_eq!(keys.press(&Key { control: true, ..down(VK_TAB, true) }, true, true), (false, vec![]));
        assert_eq!(keys.press(&down(VK_TAB, true), true, false), (false, vec![]));
    }
}
