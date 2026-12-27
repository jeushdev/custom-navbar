//! The settings of the PC that a program may change itself. Windows has no official way to switch battery saver, do not
//! disturb or night light, so for those there is only the page in Settings.
use crate::status;
use crate::windows_list::Window;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use windows::core::{w, Result, HSTRING};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    /// Only find out what is on.
    Look,
    WiFi(bool),
    Bluetooth(bool),
    Volume(f64),
    Brightness(f64),
}

/// Whether each one is on, or None if this PC doesn't have it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Radios {
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
}

/// Changes settings on a thread of its own, because Windows can take a second to switch Wi-Fi.
pub struct QuickSettings {
    ask: Sender<Ask>,
    news: Receiver<Radios>,
}

impl QuickSettings {
    /// Sends the message to the window after each look at the radios.
    pub fn start(tell: Window, message: u32) -> Self {
        let (ask, asked) = channel();
        let (send, news) = channel();
        thread::spawn(move || {
            if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
                return;
            }
            while let Ok(first) = asked.recv() {
                let asks: Vec<Ask> = std::iter::once(first).chain(asked.try_iter()).collect();
                let mut looks = false;
                for (i, ask) in asks.iter().enumerate() {
                    // While a slider is dragged, only its newest place counts.
                    let is_old =
                        asks[i + 1..].iter().any(|later| std::mem::discriminant(later) == std::mem::discriminant(ask));
                    if !is_old {
                        looks |= run(*ask);
                    }
                }
                if looks
                    && (send.send(radios()).is_err()
                        || unsafe { PostMessageW(tell.handle(), message, None, None) }.is_err())
                {
                    return;
                }
            }
        });
        QuickSettings { ask, news }
    }

    pub fn ask(&self, ask: Ask) {
        let _ = self.ask.send(ask); // It only fails while the dock closes.
    }

    pub fn latest(&self) -> Option<Radios> {
        self.news.try_iter().last()
    }
}

/// Returns whether the radios may have changed.
fn run(ask: Ask) -> bool {
    match ask {
        Ask::Look => return true,
        Ask::Volume(level) => {
            let _ = set_volume(level);
        } // The speakers can be unplugged at any moment.
        Ask::Brightness(level) => set_brightness(level),
        Ask::WiFi(on) | Ask::Bluetooth(on) => {
            let (kind, page) = if matches!(ask, Ask::WiFi(_)) {
                (RadioKind::WiFi, "network-wifi")
            } else {
                (RadioKind::Bluetooth, "bluetooth")
            };
            let switched =
                radio(kind).map(|radio| radio.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.get());
            if !matches!(switched, Some(Ok(RadioAccessStatus::Allowed))) {
                open_page(page); // Airplane mode, or not permitted.
            }
            return true;
        }
    }
    false
}

fn radio(kind: RadioKind) -> Option<Radio> {
    // It fails if the service for it isn't running.
    Radio::GetRadiosAsync().ok()?.get().ok()?.into_iter().find(|radio| radio.Kind() == Ok(kind))
}

fn radios() -> Radios {
    let is_on = |kind| radio(kind)?.State().ok().map(|state| state == RadioState::On);
    Radios { wifi: is_on(RadioKind::WiFi), bluetooth: is_on(RadioKind::Bluetooth) }
}

/// Opens a page of Windows' Settings.
pub fn open_page(name: &str) {
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(format!("ms-settings:{name}")), None, None, SW_SHOWNORMAL)
    };
}

pub fn speakers() -> Result<IAudioEndpointVolume> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

/// From 0 to 1, or None without speakers. Muted counts as 0.
pub fn volume() -> Option<f64> {
    volume_of(&speakers().ok()?)
}

pub fn volume_of(speakers: &IAudioEndpointVolume) -> Option<f64> {
    unsafe {
        Some(if speakers.GetMute().ok()?.as_bool() { 0.0 } else { speakers.GetMasterVolumeLevelScalar().ok()? as f64 })
    }
}

fn set_volume(level: f64) -> Result<()> {
    let speakers = speakers()?;
    unsafe {
        speakers.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0) as f32, std::ptr::null())?;
        speakers.SetMute(level <= 0.0, std::ptr::null())
    }
}

/// From 0 to 1, or None if the PC has no built-in screen.
pub fn brightness() -> Option<f64> {
    const QUERY: u32 = 0x230498;
    let mut state = [0u8; 3]; // Which of the two counts, then the brightness on power and on battery.
    ask_screen(QUERY, &[], &mut state)?;
    Some(state[power_source() as usize] as f64 / 100.0)
}

/// The screen has a brightness for each: 1 is plugged in, 2 is on battery.
fn power_source() -> u8 {
    if status::battery().is_some_and(|battery| !battery.plugged_in) {
        2
    } else {
        1
    }
}

fn set_brightness(level: f64) {
    const SET: u32 = 0x23049C;
    let percent = (level * 100.0).round().clamp(1.0, 100.0) as u8; // At 0 some screens go black.
    let _ = ask_screen(SET, &[power_source(), percent, percent], &mut []);
}

fn ask_screen(request: u32, input: &[u8], output: &mut [u8]) -> Option<()> {
    unsafe {
        let screen = CreateFileW(
            w!(r"\\.\LCD"),
            GENERIC_READ.0 | GENERIC_WRITE.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()?;
        let mut length = 0;
        let done = DeviceIoControl(
            screen,
            request,
            Some(input.as_ptr() as _),
            input.len() as u32,
            Some(output.as_mut_ptr() as _),
            output.len() as u32,
            Some(&mut length),
            None,
        );
        let _ = CloseHandle(screen);
        done.ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "sets the volume and the brightness, to what they are"]
    fn sets_what_it_reads() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.unwrap();
        println!("{:?}, volume {:?}, brightness {:?}", radios(), volume(), brightness());
        if let Some(level) = volume().filter(|level| *level > 0.0) {
            set_volume(level).unwrap();
            assert_eq!(volume(), Some(level));
        }
        if let Some(level) = brightness() {
            set_brightness(level);
            assert_eq!(brightness(), Some(level));
        }
    }
}
