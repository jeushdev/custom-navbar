//! Hides the Windows taskbar and brings it back. A small second process brings it back if the dock crashes, and
//! Ctrl+Alt+B ends a dock that hangs.
use crate::recovery;
use crate::settings::Settings;
use crate::windows_list::{windows_of_class, Window};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::Instant;
use windows::Win32::Foundation::{HWND, LPARAM, WAIT_OBJECT_0};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT};
use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::*;

/// What comes after it are the arguments of the dock, for the one that takes over after a crash.
const THEN: &str = "--then";
/// Tests hide windows of their own, and only write down what the real taskbar would be told.
const TEST_CLASS: &str = "Dockcraft test taskbar";

pub struct Taskbar {
    bars: Bars,
    settings_file: PathBuf,
    guard: Option<Child>,
}

/// The taskbars of all screens.
struct Bars {
    test_log: Option<PathBuf>,
}

impl Bars {
    fn new(settings_file: &Path, is_test: bool) -> Self {
        Bars { test_log: is_test.then(|| settings_file.with_extension("log")) }
    }

    fn windows(&self) -> Vec<Window> {
        // The dock has a window of the first class too.
        let classes: &[&str] =
            if self.test_log.is_some() { &[TEST_CLASS] } else { &["Shell_TrayWnd", "Shell_SecondaryTrayWnd"] };
        classes
            .iter()
            .flat_map(|class| windows_of_class(class))
            .filter(|window| window.process() != std::process::id())
            .collect()
    }

    fn tell(&self, message: u32, state: isize) -> i32 {
        if let Some(log) = &self.test_log {
            if message == ABM_SETSTATE {
                let mut file = std::fs::OpenOptions::new().create(true).append(true).open(log).expect("the test's log");
                writeln!(file, "Taskbar state {state}").expect("the test's log");
            }
            return 2;
        }
        let window = self.windows().first().map_or(HWND::default(), |window| window.handle());
        let mut data = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: window,
            lParam: LPARAM(state),
            ..Default::default()
        };
        unsafe { SHAppBarMessage(message, &mut data) as i32 }
    }

    /// Gives the taskbar back as it was before, if it was hidden.
    fn restore(&self, settings: &mut Settings, file: &Path) {
        let Some(before) = settings.taskbar_state_before else { return };
        for window in self.windows() {
            let _ = unsafe { ShowWindow(window.handle(), SW_SHOWNA) };
        }
        self.tell(ABM_SETSTATE, before as isize);
        settings.taskbar_state_before = None;
        let _ = settings.save(file); // Left as it was, it is only restored once more.
    }
}

impl Taskbar {
    pub fn new(settings_file: &Path, is_test: bool) -> Self {
        Taskbar { bars: Bars::new(settings_file, is_test), settings_file: settings_file.into(), guard: None }
    }

    /// It stays visible if there can be no safeguard, or if its own state can't be kept.
    pub fn hide(&mut self, settings: &mut Settings) {
        // A value left here means the dock was cut off while the taskbar was hidden, so it still holds the person's own setting.
        let before = settings.taskbar_state_before.unwrap_or_else(|| self.bars.tell(ABM_GETSTATE, 0));
        (settings.taskbar_state_before, settings.hide_taskbar) = (Some(before), true);
        if settings.save(&self.settings_file).is_err() || !self.has_guard() {
            settings.taskbar_state_before = None;
            return;
        }
        self.bars.tell(ABM_SETSTATE, ABS_AUTOHIDE as isize); // Gives the taskbar's space back to other windows.
        self.keep_hidden();
    }

    /// Starts one if there is none.
    fn has_guard(&mut self) -> bool {
        if self.guard.as_mut().is_some_and(|guard| matches!(guard.try_wait(), Ok(None))) {
            return true;
        }
        self.guard = std::env::current_exe().ok().and_then(|program| {
            let mut command = Command::new(program);
            command.arg("--guard").arg(std::process::id().to_string()).arg("--settings").arg(&self.settings_file);
            if self.bars.test_log.is_some() {
                command.arg("--test");
            }
            command.arg(THEN).args(std::env::args_os().skip(1));
            command.spawn().ok()
        });
        self.guard.is_some()
    }

    /// Windows shows the taskbar again on its own, for example when Explorer restarts. The safeguard has to stay too.
    pub fn keep_hidden(&mut self) {
        if !self.has_guard() {
            return;
        }
        for window in self.bars.windows() {
            if unsafe { IsWindowVisible(window.handle()) }.as_bool() {
                let _ = unsafe { ShowWindowAsync(window.handle(), SW_HIDE) }; // It never waits for a busy Explorer.
            }
        }
    }

    /// Brings it back, for good or only until the dock starts again.
    pub fn show(&mut self, settings: &mut Settings, keep_setting: bool) {
        if !keep_setting {
            settings.hide_taskbar = false;
        }
        self.bars.restore(settings, &self.settings_file);
        if let Some(mut guard) = self.guard.take() {
            let _ = guard.kill();
        }
    }
}

/// What the second process does: it waits for the dock to end, or for Ctrl+Alt+B to end it, then brings the taskbar
/// back. After a crash it starts a new dock too.
pub fn guard(dock: u32, settings_file: &Path, is_test: bool) {
    let (start, mut crashed) = (Instant::now(), false);
    let at_start = Settings::load(settings_file);
    unsafe {
        // If it can't be opened, the dock ended before this process started.
        if let Ok(dock) =
            OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, dock)
        {
            if !is_test {
                let _ = RegisterHotKey(None, 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, 'B' as u32);
            }
            while MsgWaitForMultipleObjects(Some(&[dock]), false, INFINITE, QS_ALLINPUT) != WAIT_OBJECT_0 {
                let mut message = MSG::default();
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    if message.message == WM_HOTKEY {
                        let _ = TerminateProcess(dock, 1);
                    }
                }
            }
            let mut code = 0;
            crashed = GetExitCodeProcess(dock, &mut code).is_ok() && recovery::is_crash(code);
        }
    }
    let mut settings = Settings::load(settings_file);
    // The crash may have damaged the file, but the taskbar has to come back in any case.
    settings.taskbar_state_before = settings.taskbar_state_before.or(at_start.taskbar_state_before);
    Bars::new(settings_file, is_test).restore(&mut settings, settings_file);
    if crashed {
        let arguments: Vec<_> = std::env::args_os().skip_while(|argument| argument != THEN).skip(1).collect();
        recovery::start_another(&arguments, start.elapsed());
    }
}
