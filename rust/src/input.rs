//! The mouse and keyboard: where the mouse is, whether something was used, and pressing Windows' own shortcuts.
use windows::Win32::Foundation::{BOOL, HANDLE, HGLOBAL, HWND, POINT, RECT};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, SetForegroundWindow, SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
};

/// Pressing this does nothing.
pub const UNUSED_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);
/// Marks key presses made by the dock itself.
pub const OWN_INPUT: usize = 0x444F434B;

pub fn mouse() -> (i32, i32) {
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    (point.x, point.y)
}

/// Whether Windows is set to show animations.
pub fn animates() -> bool {
    let mut animates = BOOL(1);
    let _ = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut animates as *mut _ as _), Default::default())
    };
    animates.as_bool()
}

/// Presses the keys together, the first one held until the end.
pub fn press(keys: &[VIRTUAL_KEY]) {
    let key = |key: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: OWN_INPUT,
            },
        },
    };
    let inputs: Vec<INPUT> =
        keys.iter().map(|k| key(*k, false)).chain(keys.iter().rev().map(|k| key(*k, true))).collect();
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

/// Gives a window of the dock the focus. Windows only allows this to the program that had the latest input, so if it
/// refuses, an unused key press counts as that.
pub fn take_focus(window: HWND) {
    for _ in 0..4 {
        let _ = unsafe { SetForegroundWindow(window) };
        if unsafe { GetForegroundWindow() } == window {
            return;
        }
        press(&[UNUSED_KEY]);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

pub fn clipboard_text(window: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(window).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|data| {
            let memory = HGLOBAL(data.0);
            let start = GlobalLock(memory) as *const u16;
            if start.is_null() {
                return None;
            }
            let letters = std::slice::from_raw_parts(start, GlobalSize(memory) / 2);
            let end = letters.iter().position(|letter| *letter == 0).unwrap_or(letters.len());
            let text = String::from_utf16_lossy(&letters[..end]);
            let _ = GlobalUnlock(memory);
            Some(text)
        });
        let _ = CloseClipboard();
        text
    }
}

pub fn set_clipboard_text(window: HWND, text: &str) {
    unsafe {
        if OpenClipboard(window).is_err() {
            return; // Another program is using it.
        }
        let letters: Vec<u16> = text.encode_utf16().chain([0]).collect();
        if let (Ok(()), Ok(memory)) = (EmptyClipboard(), GlobalAlloc(GMEM_MOVEABLE, letters.len() * 2)) {
            let start = GlobalLock(memory) as *mut u16;
            if !start.is_null() {
                std::ptr::copy_nonoverlapping(letters.as_ptr(), start, letters.len());
                let _ = GlobalUnlock(memory);
                let _ = SetClipboardData(CF_UNICODETEXT.0 as u32, HANDLE(memory.0));
                // Windows owns the memory from here on.
            }
        }
        let _ = CloseClipboard();
    }
}

pub fn is_escape_down() -> bool {
    let state = unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) };
    state < 0
}

/// Notices a click, a scroll or typing, without ever learning which key was pressed: Windows only says when the last
/// input was. Input that leaves the mouse where it is wasn't a mouse move.
#[derive(Default)]
pub struct InputWatch {
    last_input: u32,
    last_position: (i32, i32),
    /// What the previous call found.
    pub has_clicked: bool,
}

impl InputWatch {
    /// Whether the person clicked, scrolled or typed since the previous call.
    pub fn has_acted(&mut self, mouse: (i32, i32), screen: RECT) -> bool {
        // Held now, or pressed since the last call. Asks about all of them, because asking resets each one.
        self.has_clicked = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
            .map(|button| unsafe { GetAsyncKeyState(button.0 as i32) } != 0)
            .contains(&true);
        let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let _ = unsafe { GetLastInputInfo(&mut info) };
        // Pushing the mouse against the side of the screen is input too, but doesn't move it.
        let at_side = mouse.0 <= screen.left
            || mouse.1 <= screen.top
            || mouse.0 >= screen.right - 1
            || mouse.1 >= screen.bottom - 1;
        let without_moving = info.dwTime != self.last_input && mouse == self.last_position && !at_side;
        (self.last_input, self.last_position) = (info.dwTime, mouse);
        self.has_clicked || without_moving
    }
}
