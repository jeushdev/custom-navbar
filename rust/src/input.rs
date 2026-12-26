//! The mouse and keyboard: where the mouse is, whether something was used, and pressing Windows' own shortcuts.
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// Marks key presses made by the dock itself.
pub const OWN_INPUT: usize = 0x444F434B;

pub fn mouse() -> (i32, i32) {
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    (point.x, point.y)
}

/// Presses the keys together, the first one held until the end.
pub fn press(keys: &[VIRTUAL_KEY]) {
    let key = |key: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, time: 0, dwExtraInfo: OWN_INPUT } },
    };
    let inputs: Vec<INPUT> = keys.iter().map(|k| key(*k, false)).chain(keys.iter().rev().map(|k| key(*k, true))).collect();
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

/// Notices a click, a scroll or typing, without ever learning which key was pressed: Windows only says when the last
/// input was. Input that leaves the mouse where it is wasn't a mouse move.
#[derive(Default)]
pub struct InputWatch { last_input: u32, last_position: (i32, i32) }

impl InputWatch {
    /// Whether the person clicked, scrolled or typed since the previous call.
    pub fn has_acted(&mut self, mouse: (i32, i32), screen: RECT) -> bool {
        // Held now, or pressed since the last call. Asks about all of them, because asking resets each one.
        let clicked = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].map(|button| unsafe { GetAsyncKeyState(button.0 as i32) } != 0).contains(&true);
        let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let _ = unsafe { GetLastInputInfo(&mut info) };
        // Pushing the mouse against the side of the screen is input too, but doesn't move it.
        let at_side = mouse.0 <= screen.left || mouse.1 <= screen.top || mouse.0 >= screen.right - 1 || mouse.1 >= screen.bottom - 1;
        let without_moving = info.dwTime != self.last_input && mouse == self.last_position && !at_side;
        (self.last_input, self.last_position) = (info.dwTime, mouse);
        clicked || without_moving
    }
}
