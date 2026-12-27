//! What the desktop widgets show of the PC and the world: the song, how hard the PC works, plan usage and the weather.
//! Other programs and the internet can be slow, so all of it is read away from the dock's own thread.
use crate::dates::uses_fahrenheit;
use crate::settings;
use crate::status::Media;
use crate::usage;
use crate::widget_art::Sky;
use crate::widget_cards::{Report, Song, Weather};
use crate::widget_state::Town;
use crate::windows_list::Window;
use serde_json::Value;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;
use windows::core::{w, Error, Result, HSTRING, PCWSTR};
use windows::Foundation::Uri;
use windows::Win32::Foundation::{E_FAIL, FILETIME};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Only what a shown widget needs is read.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Wants {
    pub song: bool,
    pub load: bool,
    pub usage: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Press {
    Previous,
    PlayOrPause,
    Next,
}

enum Ask {
    Wants(Wants),
    Press(Press),
}

#[derive(Debug)]
pub enum News {
    Song(Option<Song>),
    /// The parts of the processor's time and of the memory that are in use.
    Load(f64, f64),
    /// Used percent, and when it starts over.
    Usage(Option<(f64, i64)>),
    Weather(Town, Report),
    /// The town with the name that was looked for.
    Found(String, Result<Option<Town>>),
}

pub struct Readings {
    ask: Sender<Ask>,
    send: Sender<News>,
    news: Receiver<News>,
    tell: Window,
    message: u32,
    is_test: bool,
}

impl Readings {
    /// Sends the message to the window whenever there is news. A test only gets samples.
    pub fn start(tell: Window, message: u32, is_test: bool) -> Self {
        let ((send, news), (ask, asked)) = (channel(), channel());
        let readings = Readings { ask, send, news, tell, message, is_test };
        if !is_test {
            let report = readings.reporter();
            thread::spawn(move || run(asked, report));
        }
        readings
    }

    fn reporter(&self) -> impl Fn(News) -> bool {
        let (send, tell, message) = (self.send.clone(), self.tell, self.message);
        move |news| send.send(news).is_ok() && unsafe { PostMessageW(tell.handle(), message, None, None) }.is_ok()
    }

    pub fn news(&self) -> Vec<News> {
        self.news.try_iter().collect()
    }

    pub fn want(&self, wants: Wants) {
        let _ = self.ask.send(Ask::Wants(wants)); // It only fails for a test.
        if self.is_test {
            let report = self.reporter();
            report(News::Song(Some(Song {
                title: "Snowfall waltz".into(),
                artist: "Sample artist".into(),
                playing: true,
                at: 0.4,
            })));
            report(News::Load(0.35, 0.6));
            report(News::Usage(Some((38.0, usage::now() + 7800))));
        }
    }

    pub fn press(&self, press: Press) {
        let _ = self.ask.send(Ask::Press(press));
    }

    pub fn look_outside(&self, town: Town) {
        let (report, is_test) = (self.reporter(), self.is_test);
        thread::spawn(move || {
            let weather = if is_test {
                Ok(Weather { sky: Sky::Rain, name: "Rain", now: 24.0, high: 27.0, low: 21.0 })
            } else {
                weather(&town)
            };
            report(News::Weather(town, weather.map_or(Report::Offline, Report::Known)));
        });
    }

    pub fn find(&self, name: String) {
        let (report, is_test) = (self.reporter(), self.is_test);
        thread::spawn(move || {
            let sample = Town { name: "Sampleville".into(), latitude: 1.0, longitude: 2.0 };
            let found = if is_test { Ok((name != "Nowhere").then_some(sample)) } else { find(&name) };
            report(News::Found(name, found));
        });
    }
}

fn run(asked: Receiver<Ask>, report: impl Fn(News) -> bool) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut wants = Wants::default();
    let mut media: Option<Media> = None;
    let mut before = processor_times();
    loop {
        if wants.song {
            media = media.or_else(|| Media::new().ok());
            let song = media.as_ref().and_then(Media::song).map(|(title, artist, playing, at)| Song {
                title,
                artist,
                playing,
                at,
            });
            if !report(News::Song(song)) {
                return;
            }
        }
        if wants.load {
            let now = processor_times();
            let (idle, all) = (now.0 - before.0, now.1 - before.1);
            before = now;
            let busy = if all == 0 { 0.0 } else { 1.0 - idle as f64 / all as f64 };
            if !report(News::Load(busy.clamp(0.0, 1.0), memory())) {
                return;
            }
        }
        if wants.usage
            && !report(News::Usage(
                usage::read(&settings::usage_file()).map(|usage| (usage.used_percent, usage.resets_at)),
            ))
        {
            return;
        }
        // Without anything to read it sleeps until something is asked.
        let ask = if wants == Wants::default() {
            asked.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            asked.recv_timeout(Duration::from_secs(1))
        };
        match ask {
            Ok(Ask::Wants(new)) => wants = new,
            Ok(Ask::Press(press)) => {
                if let Some(media) = &media {
                    let _ = match press {
                        Press::Previous => media.previous(),
                        Press::PlayOrPause => media.play_or_pause(),
                        Press::Next => media.next(),
                    };
                    thread::sleep(Duration::from_millis(250)); // The player needs a moment.
                }
            }
            Err(RecvTimeoutError::Timeout) => (),
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// The idle time and all time of all processors together.
fn processor_times() -> (u64, u64) {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    let _ = unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) };
    let ticks = |time: FILETIME| (time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64;
    (ticks(idle), ticks(kernel) + ticks(user)) // The kernel's time includes the idle time.
}

fn memory() -> f64 {
    let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut memory) };
    memory.dwMemoryLoad as f64 / 100.0
}

/// A connection of WinHTTP, or a part of one.
struct Handle(*mut std::ffi::c_void);

impl Handle {
    fn new(handle: *mut std::ffi::c_void) -> Result<Self> {
        if handle.is_null() {
            Err(Error::from_win32())
        } else {
            Ok(Handle(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Windows' other web client, HttpClient, refuses the certificate of Open-Meteo, although it is valid.
fn get(server: &str, path: &str) -> Result<Value> {
    const LONGEST_WAIT: i32 = 15_000;
    unsafe {
        let session = Handle::new(WinHttpOpen(w!("Dockcraft"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(session.0, LONGEST_WAIT, LONGEST_WAIT, LONGEST_WAIT, LONGEST_WAIT)?;
        let connection =
            Handle::new(WinHttpConnect(session.0, &HSTRING::from(server), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &HSTRING::from(path),
            None,
            None,
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let (mut status, mut size) = (0u32, size_of::<u32>() as u32);
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut _ as _),
            &mut size,
            std::ptr::null_mut(),
        )?;
        let (mut text, mut part) = (vec![], [0u8; 4096]);
        loop {
            let mut read = 0;
            WinHttpReadData(request.0, part.as_mut_ptr() as _, part.len() as u32, &mut read)?;
            if read == 0 {
                break;
            }
            text.extend(&part[..read as usize]);
        }
        if status == 200 {
            serde_json::from_slice(&text).map_err(|_| E_FAIL.into())
        } else {
            Err(E_FAIL.into())
        }
    }
}

fn find(name: &str) -> Result<Option<Town>> {
    let name = Uri::EscapeComponent(&HSTRING::from(name))?;
    Ok(first_town(&get("geocoding-api.open-meteo.com", &format!("/v1/search?count=1&format=json&name={name}"))?))
}

fn first_town(answer: &Value) -> Option<Town> {
    let town = answer.get("results")?.get(0)?;
    Some(Town {
        name: town.get("name")?.as_str()?.into(),
        latitude: town.get("latitude")?.as_f64()?,
        longitude: town.get("longitude")?.as_f64()?,
    })
}

fn weather(town: &Town) -> Result<Weather> {
    let unit = if uses_fahrenheit() { "fahrenheit" } else { "celsius" };
    let answer = get("api.open-meteo.com", &format!(
        "/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code&daily=temperature_2m_max,temperature_2m_min&forecast_days=1&timezone=auto&temperature_unit={unit}",
        town.latitude, town.longitude
    ))?;
    read_weather(&answer).ok_or_else(|| E_FAIL.into())
}

fn read_weather(answer: &Value) -> Option<Weather> {
    let (current, daily) = (answer.get("current")?, answer.get("daily")?);
    let (sky, name) = sky(current.get("weather_code")?.as_i64()?);
    let today = |what: &str| daily.get(what)?.get(0)?.as_f64();
    Some(Weather {
        sky,
        name,
        now: current.get("temperature_2m")?.as_f64()?,
        high: today("temperature_2m_max")?,
        low: today("temperature_2m_min")?,
    })
}

/// The weather codes of the World Meteorological Organization, as Open-Meteo uses them.
fn sky(code: i64) -> (Sky, &'static str) {
    match code {
        0 => (Sky::Clear, "Clear"),
        1 => (Sky::Clear, "Mostly clear"),
        2 => (Sky::Cloudy, "Partly cloudy"),
        45 | 48 => (Sky::Cloudy, "Fog"),
        51..=57 => (Sky::Rain, "Drizzle"),
        61..=67 => (Sky::Rain, "Rain"),
        80..=82 => (Sky::Rain, "Showers"),
        71..=77 | 85 | 86 => (Sky::Snow, "Snow"),
        95..=99 => (Sky::Storm, "Thunderstorm"),
        _ => (Sky::Cloudy, "Cloudy"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_open_meteo_answers() {
        let answer = serde_json::from_str(r#"{"current":{"time":"2026-12-26T14:00","temperature_2m":-2.4,"weather_code":73},"daily":{"temperature_2m_max":[1.2],"temperature_2m_min":[-6.0]}}"#).unwrap();
        assert_eq!(
            read_weather(&answer),
            Some(Weather { sky: Sky::Snow, name: "Snow", now: -2.4, high: 1.2, low: -6.0 })
        );
        let towns = serde_json::from_str(
            r#"{"results":[{"name":"Sampleville","latitude":1.5,"longitude":-2.5,"country":"X"}]}"#,
        )
        .unwrap();
        assert_eq!(first_town(&towns), Some(Town { name: "Sampleville".into(), latitude: 1.5, longitude: -2.5 }));
        assert_eq!((first_town(&Value::Null), read_weather(&Value::Null)), (None, None));
    }

    #[test]
    #[ignore = "asks Open-Meteo on the internet"]
    fn finds_a_town_and_its_weather() {
        let town = find("São Paulo").unwrap().unwrap();
        let weather = weather(&town).unwrap();
        println!("{town:?} {weather:?}");
        assert!(weather.low <= weather.high);
        assert_eq!(find("Xqzzyqxx").unwrap(), None);
    }
}
