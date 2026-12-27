//! Finds everything the Start panel lists, on threads of its own: the apps, their icons, recent files and searches.
use crate::apps::StartMenu;
use crate::files::{self, RecentFile};
use crate::icon::{self, Icon};
use crate::pins;
use crate::windows_list::Window;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const RECENT_FILES: usize = 6;
const MOST_FILES: usize = 5;

pub enum News {
    Apps(Vec<(String, String)>),
    Pins(Vec<String>),
    Recent(Vec<RecentFile>),
    /// By the app's key or the file's path.
    Icons(Vec<(String, Option<Arc<Icon>>)>),
    /// With the number of the search.
    Files(u32, Vec<String>),
}

enum Job {
    Prepare { with_pins: bool },
    Icons(Vec<(String, bool)>, i32),
}

pub struct Lookup {
    jobs: Sender<Job>,
    searches: Sender<(u32, String)>,
    news: Receiver<News>,
}

/// Tests list a few of Windows' own apps and the files in a folder of theirs, so nothing of the person is shown.
#[derive(Clone)]
pub struct Pretend {
    pub files: PathBuf,
}

impl Pretend {
    fn apps(all: Vec<(String, String)>) -> Vec<(String, String)> {
        const SHOWN: [&str; 12] = [
            "Calculator",
            "Camera",
            "Clock",
            "Command Prompt",
            "Control Panel",
            "File Explorer",
            "Notepad",
            "Paint",
            "Run",
            "Settings",
            "Snipping Tool",
            "Task Manager",
        ];
        all.into_iter().filter(|(_, name)| SHOWN.contains(&name.as_str())).collect()
    }

    fn files(&self) -> Vec<RecentFile> {
        let mut found: Vec<RecentFile> = std::fs::read_dir(&self.files)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|file| {
                Some(RecentFile {
                    path: file.path().to_string_lossy().into_owned(),
                    used: file.metadata().ok()?.modified().ok()?,
                })
            })
            .collect();
        found.sort_by(|a, b| a.path.cmp(&b.path));
        found
    }
}

impl Lookup {
    /// Sends the message to the window whenever there is news.
    pub fn start(tell: Window, message: u32, pretend: Option<Pretend>) -> Self {
        let (send, news) = channel();
        let (jobs, wanted) = channel();
        let (searches, texts) = channel();
        let report = move |news: News| {
            send.send(news).is_ok() && unsafe { PostMessageW(tell.handle(), message, None, None) }.is_ok()
        };
        let (searching, pretending) = (report.clone(), pretend.clone());
        thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            work(wanted, report, pretend);
        });
        thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            search(texts, searching, pretending);
        });
        Lookup { jobs, searches, news }
    }

    pub fn prepare(&self, with_pins: bool) {
        let _ = self.jobs.send(Job::Prepare { with_pins }); // These only fail while the dock closes.
    }

    /// Asks for icons of apps (true) and files (false), no larger than this.
    pub fn load_icons(&self, wanted: Vec<(String, bool)>, side: i32) {
        let _ = self.jobs.send(Job::Icons(wanted, side));
    }

    pub fn search(&self, number: u32, text: &str) {
        let _ = self.searches.send((number, text.into()));
    }

    pub fn news(&self) -> Option<News> {
        self.news.try_recv().ok()
    }
}

fn work(jobs: Receiver<Job>, report: impl Fn(News) -> bool, pretend: Option<Pretend>) {
    for job in jobs {
        let goes_on = match job {
            Job::Prepare { with_pins } => {
                let recent = pretend.as_ref().map_or_else(|| files::recent(RECENT_FILES), |pretend| pretend.files());
                let apps = StartMenu::load().map(|menu| menu.apps).unwrap_or_default();
                let apps = if pretend.is_some() { Pretend::apps(apps) } else { apps };
                let pins = match &pretend {
                    _ if !with_pins || apps.is_empty() => None,
                    Some(_) => Some(apps.iter().take(8).map(|(key, _)| key.clone()).collect()),
                    None => Some(pins::read(&apps)),
                };
                report(News::Recent(recent))
                    && (apps.is_empty() || report(News::Apps(apps)))
                    && pins.is_none_or(|pins| report(News::Pins(pins)))
            }
            Job::Icons(wanted, side) => wanted.chunks(24).all(|some| {
                report(News::Icons(
                    some.iter()
                        .map(|(what, is_app)| {
                            let path = if *is_app && !what.contains(":\\") {
                                format!("shell:AppsFolder\\{what}")
                            } else {
                                what.clone()
                            };
                            (what.clone(), icon::of_file(&path).ok().map(|icon| Arc::new(icon.shrunk(side))))
                        })
                        .collect(),
                ))
            }),
        };
        if !goes_on {
            return; // The dock has closed.
        }
    }
}

/// Files take longer than the rest, so a search waits until the typing pauses.
fn search(texts: Receiver<(u32, String)>, report: impl Fn(News) -> bool, pretend: Option<Pretend>) {
    while let Ok(mut wanted) = texts.recv() {
        while let Ok(newer) = texts.recv_timeout(Duration::from_millis(120)) {
            wanted = newer;
        }
        let (number, text) = wanted;
        let found = match &pretend {
            Some(pretend) => pretend
                .files()
                .into_iter()
                .map(|file| file.path)
                .filter(|path| {
                    Path::new(path)
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().to_lowercase().starts_with(&text.to_lowercase()))
                })
                .collect(),
            None => files::search(&text, MOST_FILES).unwrap_or_default(), // Without the index, everything else still works.
        };
        if !report(News::Files(number, found)) {
            return;
        }
    }
}
