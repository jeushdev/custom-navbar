//! What the dock starts with for someone who is new to it: the apps on their Windows taskbar and their web browser.
use crate::apps::{self, StartMenu};
use crate::files;
use crate::settings::EXPLORER;
use crate::windows_list::Window;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::thread;
use windows::core::HSTRING;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreFromParsingName, GPS_DEFAULT};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// As many as fit on the setup's page.
const MOST: usize = 6;

#[derive(Clone, Debug, PartialEq)]
pub struct FoundApp {
    pub key: String,
    pub name: String,
    pub about: &'static str,
}

/// Looks on a thread of its own, then sends the message to the window. Tests get apps that every Windows has.
pub fn look(tell: Window, message: u32, is_test: bool) -> Receiver<Vec<FoundApp>> {
    let (send, found) = channel();
    thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let menu = StartMenu::load().unwrap_or_default();
        let _ = send.send(if is_test { samples(&menu) } else { find(&menu) }); // It only fails while the dock closes.
        let _ = unsafe { PostMessageW(tell.handle(), message, None, None) };
    });
    found
}

fn samples(menu: &StartMenu) -> Vec<FoundApp> {
    let apps = menu
        .apps
        .iter()
        .filter(|(key, name)| key != EXPLORER && ["Calculator", "Notepad", "Paint"].contains(&name.as_str()));
    let others = apps.map(|(key, name)| FoundApp { key: key.clone(), name: name.clone(), about: ON_TASKBAR }).collect();
    put_together(others, None)
}

const ON_TASKBAR: &str = "Pinned to your Windows taskbar";

pub fn find(menu: &StartMenu) -> Vec<FoundApp> {
    let browser = apps::default_browser().and_then(|path| menu.app_at(&path));
    // Apps from the Microsoft Store have no shortcut there, so they are missing. They can be pinned from Start.
    let mut links: Vec<PathBuf> = std::fs::read_dir(taskbar_folder())
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("lnk")))
        .collect();
    links.sort();
    let pinned = links
        .iter()
        .filter_map(|link| app_of(link, menu))
        .map(|(key, name)| FoundApp { key, name, about: ON_TASKBAR })
        .collect();
    put_together(pinned, browser.map(|(key, name)| FoundApp { key, name, about: "Your web browser" }))
}

/// The file explorer first, then the browser, then the others, each of them once.
fn put_together(pinned: Vec<FoundApp>, browser: Option<FoundApp>) -> Vec<FoundApp> {
    let explorer = FoundApp { key: EXPLORER.into(), name: "File Explorer".into(), about: "Your files and folders" };
    let mut all: Vec<FoundApp> = vec![];
    for app in [explorer].into_iter().chain(browser).chain(pinned) {
        if all.len() < MOST && !all.iter().any(|known| known.key.to_lowercase() == app.key.to_lowercase()) {
            all.push(app);
        }
    }
    all
}

fn taskbar_folder() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar")
}

/// Web apps share one program, so the ID counts before the path.
fn app_of(link: &Path, menu: &StartMenu) -> Option<(String, String)> {
    let id = unsafe {
        SHGetPropertyStoreFromParsingName::<_, _, IPropertyStore>(&HSTRING::from(link), None, GPS_DEFAULT)
            .and_then(|store| store.GetValue(&PKEY_AppUserModel_ID))
    };
    let id = id.ok().map(|id| id.to_string()).filter(|id| !id.is_empty());
    id.and_then(|id| menu.app_with(&id)).or_else(|| menu.app_at(&files::target_of(link).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_each_app_once() {
        let app = |key: &str| FoundApp { key: key.into(), name: key.into(), about: "" };
        let found = put_together(["a", "b", "Fox", EXPLORER, "c", "d", "e"].map(app).into(), Some(app("fox")));
        assert_eq!(found.iter().map(|app| app.key.as_str()).collect::<Vec<_>>(), [EXPLORER, "fox", "a", "b", "c", "d"]);
        assert_eq!(put_together(vec![], None).len(), 1);
    }
}
