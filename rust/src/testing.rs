//! Stands in for the mouse, the windows and the apps of the person, so tests never touch the real ones. Another program
//! sends messages to the dock to say where the mouse is and what is going on, and to ask what the dock did.
use crate::hiding::Situation;
use crate::windows_list::Window;
use std::io::Write;
use std::path::PathBuf;
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

pub struct Test {
    pub mouse: (i32, i32),
    pub situation: u32,
    pub menu_choice: Option<usize>,
    pub front: Window,
    log: PathBuf,
}

impl Test {
    pub const MESSAGE: u32 = WM_APP + 20;
    // What the message is about.
    pub const SET_MOUSE: usize = 0;
    pub const SET_SITUATION: usize = 1;
    pub const SET_MENU_CHOICE: usize = 2;
    pub const OFFSET: usize = 3;
    pub const STATE: usize = 4;
    pub const GROWTH: usize = 5;
    /// The middle of the first part. Higher numbers are the parts after it.
    pub const PART: usize = 100;
    // The bits of a situation.
    pub const APP_IN_FRONT: u32 = 1;
    pub const ACTED: u32 = 2;
    pub const FULL_SCREEN: u32 = 4;
    pub const COVERED: u32 = 8;

    pub fn new(log: PathBuf) -> Self {
        Test { mouse: (-1, -1), situation: 0, menu_choice: None, front: Window(0), log }
    }

    pub fn situation(&mut self, common: Situation) -> Situation {
        let on = |bit| self.situation & bit != 0;
        Situation { acted: on(Self::ACTED), app_in_front: Some(on(Self::APP_IN_FRONT)), full_screen: on(Self::FULL_SCREEN), covered: on(Self::COVERED), ..common }
    }

    pub fn log(&self, line: &str) {
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&self.log).expect("the test's log");
        writeln!(file, "{line}").expect("the test's log");
    }
}
