//! Reads everything the dock shows once a second on a thread of its own, because other programs can be slow to answer.
use crate::apps::{Apps, StartMenu};
use crate::settings;
use crate::view::Facts;
use crate::windows_list::Window;
use crate::{quick_settings, status, usage};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::Globalization::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, PostMessageW};

/// Every how many seconds it asks again for what costs a lot to ask.
const CLOSE_LOOK: u64 = 5;

/// Reading the Start menu again is slow, so many new programs at once wait this long for it.
const MENU_LASTS: Duration = Duration::from_secs(60);

/// What the dock asks of the thread.
pub enum Ask {
    Pinned(Vec<String>),
    Previous,
    PlayOrPause,
    Next,
    LookAgainSoon,
}

pub struct Watch {
    ask: Sender<Ask>,
    facts: Receiver<Facts>,
}

impl Watch {
    /// Sends the message to the window whenever there are new facts.
    pub fn start(pinned: Vec<String>, tell: Window, message: u32) -> Self {
        let (send, facts) = channel();
        let (ask, asked) = channel();
        thread::spawn(move || {
            run(pinned, asked, |facts| {
                send.send(facts).is_ok() && unsafe { PostMessageW(tell.handle(), message, None, None) }.is_ok()
            })
        });
        Watch { ask, facts }
    }

    pub fn ask(&self, ask: Ask) {
        let _ = self.ask.send(ask); // It only fails while the dock closes.
    }

    pub fn latest(&self) -> Option<Facts> {
        self.facts.try_iter().last()
    }
}

fn run(mut pinned: Vec<String>, asked: Receiver<Ask>, tell: impl Fn(Facts) -> bool) {
    if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
        return;
    }
    let mut apps = Apps::default();
    let mut menu_read_at = None;
    let mut media = status::Media::new().ok();
    let mut active = Window(0);
    // These cost far more to ask for than all the rest, and hardly ever change.
    let (network_news, mut network) = (status::network_news(), None);
    let (mut speakers, mut usage, mut uses_claude) = (None, None, false);
    for second in 0u64.. {
        let look_closely = second % CLOSE_LOOK == 0;
        let is_old = menu_read_at.is_none_or(|at: Instant| at.elapsed() > MENU_LASTS);
        if (look_closely && apps.lacks_menu()) || (is_old && apps.has_new_stranger()) {
            if let Ok(menu) = StartMenu::load() {
                apps.set_start_menu(menu);
            }
            menu_read_at = Some(Instant::now());
        }
        if network_news.swap(false, Ordering::Relaxed) || look_closely {
            network = status::network();
        }
        if look_closely {
            speakers = quick_settings::speakers().ok(); // Others may be in use now.
            let file = settings::usage_file();
            (usage, uses_claude) = (usage::read(&file), file.exists());
        }
        let front = Window::foreground();
        if !is_own(front) {
            active = front;
        }
        media = media.or_else(|| status::Media::new().ok());
        let facts = Facts {
            apps: apps.list(&pinned, active),
            track: media.as_ref().and_then(|media| media.track()),
            usage: usage.as_ref().map(|usage| (usage.used_percent, time_left(usage.resets_at - usage::now()))),
            usage_resets_at: usage.as_ref().map(|usage| usage.resets_at),
            network: network.clone(),
            battery: status::battery(),
            volume: speakers.as_ref().and_then(quick_settings::volume_of),
            uses_claude,
            ..Facts::default()
        };
        if !tell(facts) {
            return; // The dock has closed.
        }
        match asked.recv_timeout(Duration::from_secs(1)) {
            Ok(ask) => {
                let _ = match (ask, &media) {
                    (Ask::Pinned(keys), _) => {
                        pinned = keys;
                        Ok(true)
                    }
                    (Ask::Previous, Some(media)) => media.previous(),
                    (Ask::PlayOrPause, Some(media)) => media.play_or_pause(),
                    (Ask::Next, Some(media)) => media.next(),
                    (Ask::LookAgainSoon, _) => {
                        thread::sleep(Duration::from_millis(250));
                        Ok(true)
                    }
                    (_, None) => Ok(false),
                };
            }
            Err(RecvTimeoutError::Timeout) => (),
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn time_left(seconds: i64) -> String {
    let minutes = seconds / 60;
    if minutes >= 60 {
        format!("{}h {}m", minutes / 60, minutes % 60)
    } else {
        format!("{minutes}m")
    }
}

fn is_own(window: Window) -> bool {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window.handle(), Some(&mut process)) };
    process == unsafe { GetCurrentProcessId() }
}

/// The time and date now, the way the person's own Windows writes them, or shorter for an upright dock.
pub fn clock(upright: bool) -> (String, String) {
    if upright {
        (time(None, w!("h:mm")), date(None, w!("d MMM")))
    } else {
        (time(None, PCWSTR::null()), date(None, w!("ddd d MMM")))
    }
}

/// The hour of the day, with the minutes as a part of it.
pub fn hour() -> f64 {
    let now = unsafe { GetLocalTime() };
    now.wHour as f64 + now.wMinute as f64 / 60.0
}

fn time(at: Option<&SYSTEMTIME>, format: PCWSTR) -> String {
    let mut text = [0u16; 64];
    let length = unsafe { GetTimeFormatEx(None, TIME_NOSECONDS, at.map(|at| at as *const _), format, Some(&mut text)) };
    String::from_utf16_lossy(&text[..(length as usize).saturating_sub(1)])
}

fn date(at: Option<&SYSTEMTIME>, format: PCWSTR) -> String {
    let mut text = [0u16; 64];
    let length = unsafe {
        GetDateFormatEx(None, ENUM_DATE_FORMATS_FLAGS(0), at.map(|at| at as *const _), format, Some(&mut text), None)
    };
    String::from_utf16_lossy(&text[..(length as usize).saturating_sub(1)])
}

/// The day in full, for the clock's tooltip.
pub fn long_clock() -> String {
    format!("{}, {}", date(None, w!("dddd d MMMM")), time(None, PCWSTR::null()))
}

fn local(seconds: i64) -> SYSTEMTIME {
    let ticks = (seconds + 11_644_473_600) * 10_000_000;
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // They only fail for times far outside of anything real.
    let _ = unsafe {
        FileTimeToSystemTime(&FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 }, &mut utc)
            .and_then(|_| SystemTimeToTzSpecificLocalTime(None, &utc, &mut local))
    };
    local
}

/// The time of day at this many seconds since 1970, where the person is.
pub fn local_time(seconds: i64) -> String {
    time(Some(&local(seconds)), PCWSTR::null())
}

/// The day at this many seconds since 1970, such as 5 Dec.
pub fn local_day(seconds: i64) -> String {
    date(Some(&local(seconds)), w!("d MMM"))
}
