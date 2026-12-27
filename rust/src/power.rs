//! Locking, sleeping and shutting down. Windows still asks about unsaved work before it signs out, restarts or shuts down.
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::thread;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Power {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

impl Power {
    pub fn run(self) {
        match self {
            Power::Lock => {
                let _ = unsafe { LockWorkStation() };
            }
            Power::Sleep => {
                thread::spawn(|| unsafe { SetSuspendState(false, false, false) });
            }
            Power::SignOut => shutdown(&["/l"]),
            Power::Restart => shutdown(&["/r", "/t", "0"]),
            Power::ShutDown => shutdown(&["/s", "/hybrid", "/t", "0"]),
        }
    }
}

fn shutdown(arguments: &[&str]) {
    let _ = Command::new("shutdown.exe").args(arguments).creation_flags(CREATE_NO_WINDOW.0).spawn();
}
