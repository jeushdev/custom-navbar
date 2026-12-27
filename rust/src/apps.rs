//! The apps on the dock: the pinned ones first, then the other open ones, each with its windows.
use crate::icon::{self, Icon};
use crate::windows_list::{app_windows, Window};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use windows::core::{h, PWSTR};
use windows::core::{Interface, Result, HSTRING, VARIANT};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::UI::Shell::{
    AssocQueryStringW, FolderItem2, IShellDispatch, Shell, ShellExecuteW, ASSOCF_NONE, ASSOCSTR_EXECUTABLE,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// What the dock draws for one app. The key is the app's ID in the Start menu, or its exe path if it has none.
#[derive(Clone, Debug, PartialEq)]
pub struct DockItem {
    pub key: String,
    pub name: String,
    pub icon: Option<Arc<Icon>>,
    pub windows: Vec<OpenWindow>,
    pub is_active: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpenWindow {
    pub window: Window,
    pub title: String,
}

/// Windows treats the names of apps and files the same whatever their capitals are.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Folded(String);

impl From<&str> for Folded {
    fn from(text: &str) -> Self {
        Folded(text.to_lowercase())
    }
}

/// The Start menu's list of apps.
#[derive(Default)]
pub struct StartMenu {
    names: HashMap<Folded, String>,
    ids_by_path: HashMap<Folded, String>,
    /// Keys and names, without its web links, manuals and uninstallers.
    pub apps: Vec<(String, String)>,
}

impl StartMenu {
    /// Slow, so call it on a thread of its own, one that is a single-threaded apartment.
    pub fn load() -> Result<Self> {
        unsafe {
            let shell: IShellDispatch = CoCreateInstance(&Shell, None, CLSCTX_ALL)?;
            let items = shell.NameSpace(&VARIANT::from("shell:AppsFolder"))?.Items()?;
            let mut menu = StartMenu::default();
            for i in 0..items.Count()? {
                let item = items.Item(&VARIANT::from(i))?;
                let (id, name) = (item.Path()?.to_string(), item.Name()?.to_string());
                let target = item.cast::<FolderItem2>()?.ExtendedProperty(&"System.Link.TargetParsingPath".into());
                menu.add(id, name, target.ok().map(|path| path.to_string()).filter(|path| !path.is_empty()));
            }
            menu.apps.sort_by_cached_key(|(_, name)| name.to_lowercase());
            Ok(menu)
        }
    }

    /// The key and name of the app with this ID.
    pub fn app_with(&self, id: &str) -> Option<(String, String)> {
        self.apps.iter().find(|(key, _)| key.eq_ignore_ascii_case(id)).cloned()
    }

    /// The key and name of the app that this program belongs to.
    pub fn app_at(&self, path: &str) -> Option<(String, String)> {
        self.app_with(self.ids_by_path.get(&path.into())?)
    }

    fn add(&mut self, id: String, name: String, target: Option<String>) {
        if let Some(path) = target {
            self.ids_by_path.entry(path.as_str().into()).or_insert_with(|| id.clone());
        }
        if self.names.insert(id.as_str().into(), name.clone()).is_none() && is_app(&id, &name) {
            self.apps.push((id, name));
        }
    }
}

fn is_app(key: &str, name: &str) -> bool {
    let extension = Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    !key.to_lowercase().starts_with("http")
        && !name.to_lowercase().starts_with("uninstall")
        && !["html", "htm", "txt", "url", "chm", "pdf"].contains(&extension.as_str())
}

#[derive(Default)]
pub struct Apps {
    menu: StartMenu,
    keys: HashMap<Window, String>,
    icons: HashMap<Folded, Option<Arc<Icon>>>,
    order: Vec<String>,
    /// Programs that were not in the Start menu when it was read. They may be new.
    strangers: HashSet<Folded>,
    has_new_stranger: bool,
}

impl Apps {
    pub fn set_start_menu(&mut self, menu: StartMenu) {
        self.menu = menu;
        self.keys.clear(); // Windows seen before the app list loaded were filed under their exe path.
        self.icons.retain(|_, icon| icon.is_some());
        self.has_new_stranger = false;
    }

    /// Whether the Start menu could not be read, as can happen right after signing in.
    pub fn lacks_menu(&self) -> bool {
        self.menu.apps.is_empty()
    }

    /// Whether a program opened that could have been installed since the Start menu was read.
    pub fn has_new_stranger(&self) -> bool {
        self.has_new_stranger
    }

    pub fn list(&mut self, pinned: &[String], active: Window) -> Vec<DockItem> {
        let open = app_windows();
        self.keys.retain(|window, _| open.contains(window));
        let mut found = vec![];
        for window in open {
            let title = window.title();
            if !title.is_empty() {
                found.push((self.key_of(window), OpenWindow { window, title }));
            }
        }
        let mut groups = group(pinned, found);
        // Open apps keep the order they appeared in, so icons do not jump when focus changes.
        groups[pinned.len()..]
            .sort_by_key(|(key, _)| self.order.iter().position(|known| known == key).unwrap_or(usize::MAX));
        self.order = groups[pinned.len()..].iter().map(|(key, _)| key.clone()).collect();
        groups
            .into_iter()
            .map(|(key, windows)| DockItem {
                name: self.name_of(&key, &windows),
                icon: self.icon_of(&key, windows.first().map(|open| open.window)),
                is_active: windows.iter().any(|open| open.window == active),
                key,
                windows,
            })
            .collect()
    }

    fn key_of(&mut self, window: Window) -> String {
        if let Some(key) = self.keys.get(&window) {
            return key.clone();
        }
        let path = window.process_path().unwrap_or_default();
        let id = window.app_id().filter(|id| path.is_empty() || self.menu.names.contains_key(&id.as_str().into()));
        let key = id.or_else(|| self.menu.ids_by_path.get(&path.as_str().into()).cloned()).unwrap_or_else(|| {
            self.has_new_stranger |= !path.is_empty() && self.strangers.insert(path.as_str().into());
            path
        });
        self.keys.insert(window, key.clone());
        key
    }

    fn name_of(&self, key: &str, windows: &[OpenWindow]) -> String {
        if let Some(name) = self.menu.names.get(&key.into()) {
            return name.clone();
        }
        windows.first().map(|open| open.title.clone()).unwrap_or_else(|| {
            Path::new(key).file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
        })
    }

    pub fn icon_of(&mut self, key: &str, window: Option<Window>) -> Option<Arc<Icon>> {
        if let Some(icon) = self.icons.get(&key.into()) {
            return icon.clone();
        }
        let icon = icon::of_file(&shell_path(key)).ok().or_else(|| window?.icon()).map(Arc::new);
        if icon.is_some() || window.is_some() {
            self.icons.insert(key.into(), icon.clone()); // Without one, its window may still offer one later.
        }
        icon
    }
}

/// Puts windows with their apps: the pinned apps in their order, then the others in the order they were found.
fn group(pinned: &[String], found: Vec<(String, OpenWindow)>) -> Vec<(String, Vec<OpenWindow>)> {
    let mut groups: Vec<(String, Vec<OpenWindow>)> = pinned.iter().map(|key| (key.clone(), vec![])).collect();
    for (key, window) in found {
        match groups.iter_mut().find(|(known, _)| Folded::from(known.as_str()) == key.as_str().into()) {
            Some((_, windows)) => windows.push(window),
            None => groups.push((key, vec![window])),
        }
    }
    for (_, windows) in &mut groups {
        windows.sort_by_key(|open| open.window); // Keeps menus in the same order.
    }
    groups
}

fn shell_path(key: &str) -> String {
    if key.contains(":\\") {
        key.to_string()
    } else {
        format!("shell:AppsFolder\\{key}")
    }
}

/// The program that opens web pages.
pub fn default_browser() -> Option<String> {
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_EXECUTABLE,
            h!("https"),
            h!("open"),
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()
    .ok()?;
    Some(String::from_utf16_lossy(&path[..(length as usize).saturating_sub(1)]))
}

/// Opens an app as if it was double-clicked. If it is gone, or the person declines the administrator prompt, nothing happens.
pub fn launch(key: &str, as_administrator: bool) {
    let verb = HSTRING::from(if as_administrator { "runas" } else { "open" });
    unsafe { ShellExecuteW(None, &verb, &HSTRING::from(shell_path(key)), None, None, SW_SHOWNORMAL) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(window: isize) -> OpenWindow {
        OpenWindow { window: Window(window), title: format!("window {window}") }
    }

    #[test]
    fn lists_pinned_apps_first_and_groups_windows() {
        let found = vec![("Notes".into(), open(9)), ("brave".into(), open(5)), ("Notes".into(), open(3))];
        let groups = group(&["Explorer".into(), "Brave".into()], found);
        assert_eq!(
            groups,
            [("Explorer".into(), vec![]), ("Brave".into(), vec![open(5)]), ("Notes".into(), vec![open(3), open(9)])]
        );
    }

    #[test]
    fn leaves_links_manuals_and_uninstallers_out() {
        assert!(is_app("Brave", "Brave") && is_app(r"C:\Tools\app.exe", "App"));
        assert!(
            !is_app("https://example.com", "Site")
                && !is_app(r"C:\Tools\Manual.PDF", "Manual")
                && !is_app("X", "Uninstall X")
        );
    }
}
