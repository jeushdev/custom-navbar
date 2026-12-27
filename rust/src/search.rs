//! Finds what matches the text typed in the Start panel. Nothing leaves the PC until the person picks the web search.
use crate::apps;
use crate::pages::PAGES;
use std::path::Path;
use std::process::Command;
use windows::core::{h, HSTRING};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const MOST_APPS: usize = 5;
const MOST_PAGES: usize = 3;

/// What opens when an entry is picked.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    App(String),
    File(String),
    Page(String),
    Web(String),
}

/// One thing to open from the Start panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub detail: String,
    pub target: Target,
}

impl Entry {
    pub fn app(key: &str, name: &str) -> Self {
        Entry { name: name.into(), detail: String::new(), target: Target::App(key.into()) }
    }

    pub fn file(path: &str, detail: String) -> Self {
        let name =
            Path::new(path).file_name().map_or_else(|| path.to_string(), |name| name.to_string_lossy().into_owned());
        Entry { name, detail, target: Target::File(path.into()) }
    }

    fn page((name, _, address): (&str, &str, &str)) -> Self {
        Entry { name: name.into(), detail: "Settings".into(), target: Target::Page(address.into()) }
    }

    pub fn web(text: &str) -> Self {
        Entry {
            name: format!("Search the web for “{text}”"),
            detail: "Opens in your browser".into(),
            target: Target::Web(text.into()),
        }
    }

    /// Shown for things without an icon.
    pub fn symbol(&self) -> Option<&'static str> {
        match self.target {
            Target::Page(_) => Some("\u{E713}"),
            Target::Web(_) => Some("\u{E774}"),
            _ => None,
        }
    }
}

impl Target {
    pub fn open(&self) {
        match self {
            Target::App(key) => apps::launch(key, false),
            Target::File(path) => open(path),
            Target::Page(address) => open(&format!("ms-settings:{address}")),
            Target::Web(text) => search_web(text),
        }
    }
}

/// Opens a file, a folder or an address with whatever Windows uses for it.
pub fn open(what: &str) {
    unsafe { ShellExecuteW(None, h!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) };
}

/// Opens the file's folder with the file selected.
pub fn show_in_folder(path: &str) {
    use std::os::windows::process::CommandExt;
    let _ = Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
}

/// Uses the search engine that the person chose in their browser, if there is a known way to ask for it.
fn search_web(text: &str) {
    const FAILED: isize = 32;
    let asked = apps::default_browser().and_then(|browser| Some((question(&browser, text)?, browser)));
    let is_open = asked.is_some_and(|(question, browser)| {
        unsafe {
            ShellExecuteW(None, h!("open"), &HSTRING::from(browser), &HSTRING::from(question), None, SW_SHOWNORMAL)
        }
        .0 as isize
            > FAILED
    });
    if !is_open {
        open(&format!("https://www.google.com/search?q={}", escaped(text)));
    }
}

/// What to start this browser with. What was typed must stay one piece, or its end could give the browser orders.
fn question(browser: &str, text: &str) -> Option<String> {
    let text = inside_quotes(text);
    match Path::new(browser).file_stem()?.to_str()?.to_lowercase().as_str() {
        "brave" | "chrome" | "chromium" | "msedge" | "vivaldi" => Some(format!("\"? {text}\"")),
        "firefox" => Some(format!("-search \"{text}\"")),
        _ => None,
    }
}

/// Windows ends quoted text at a quote, unless an odd number of backslashes comes before it.
fn inside_quotes(text: &str) -> String {
    let (mut inside, mut backslashes) = (String::new(), 0);
    for letter in text.trim_end_matches('\\').chars() {
        if letter == '"' {
            inside.extend(std::iter::repeat_n('\\', backslashes + 1));
        }
        backslashes = if letter == '\\' { backslashes + 1 } else { 0 };
        inside.push(letter);
    }
    inside
}

fn escaped(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

pub struct Found {
    pub apps: Vec<Entry>,
    pub pages: Vec<Entry>,
    pub pages_first: bool,
}

/// Apps and settings, which are found at once.
pub fn find(apps: &[(String, String)], text: &str) -> Found {
    let text = text.to_lowercase();
    let apps = best(apps.iter().map(|app| (score(&app.1, &text), app.1.as_str(), app)), MOST_APPS);
    let pages = best(
        PAGES.iter().map(|page| (score(page.0, &text).max(score(page.1, &text).min(1)), page.0, page)),
        MOST_PAGES,
    );
    let pages_first = pages.first().is_some_and(|page| apps.first().is_none_or(|app| page.0 > app.0));
    Found {
        apps: apps.into_iter().map(|(_, (key, name))| Entry::app(key, name)).collect(),
        pages: pages.into_iter().map(|(_, page)| Entry::page(*page)).collect(),
        pages_first,
    }
}

/// The highest scores first, and of those the shortest names.
fn best<'a, T>(found: impl Iterator<Item = (i32, &'a str, T)>, most: usize) -> Vec<(i32, T)> {
    let mut found: Vec<_> = found.filter(|(score, ..)| *score > 0).collect();
    found.sort_by_key(|(score, name, _)| (-score, name.chars().count()));
    found.into_iter().take(most).map(|(score, _, what)| (score, what)).collect()
}

/// 4 for the start of the name, 3 for the start of a word, 2 for the words' first letters, 1 for anywhere else. The text
/// has to be in small letters.
fn score(name: &str, text: &str) -> i32 {
    let name = name.to_lowercase();
    let is_long = text.chars().count() > 1;
    if name.starts_with(text) {
        4
    } else if name.contains(&format!(" {text}")) {
        3
    } else if is_long
        && name.split_whitespace().filter_map(|word| word.chars().next()).collect::<String>().starts_with(text)
    {
        2
    } else {
        (is_long && name.contains(text)) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.name.as_str()).collect()
    }

    #[test]
    fn puts_the_best_matches_first() {
        let apps: Vec<(String, String)> = ["Visual Studio Code", "Codex", "Barcode Maker", "Control Panel", "Notepad"]
            .map(|name| (name.to_string(), name.to_string()))
            .into();
        assert_eq!(names(&find(&apps, "Cod").apps), ["Codex", "Visual Studio Code", "Barcode Maker"]);
        assert_eq!(names(&find(&apps, "vsc").apps), ["Visual Studio Code"]);
        assert_eq!(names(&find(&apps, "o").apps), [""; 0], "one letter only counts at the start of a word");
    }

    #[test]
    fn finds_settings_by_other_words_and_puts_them_first_if_they_fit_better() {
        let apps = vec![("a".to_string(), "Blueprint".to_string())];
        let found = find(&apps, "blue");
        assert_eq!((names(&found.pages).len(), found.pages_first), (2, false));
        let found = find(&apps, "print");
        assert!(found.pages_first && found.pages[0].name == "Printers & scanners");
        assert_eq!(names(&find(&apps, "wallpaper").pages), ["Background"]);
    }

    #[test]
    fn asks_browsers_in_their_own_way() {
        assert_eq!(question(r"C:\Apps\Brave.exe", r#"a "b" c\"#).unwrap(), r#""? a \"b\" c""#);
        // The typed backslash must not cancel the one that keeps the quote inside.
        assert_eq!(question(r"C:\Apps\Brave.exe", r#"a\" --flag"#).unwrap(), r#""? a\\\" --flag""#);
        assert_eq!(question(r"C:\Apps\Brave.exe", r"C:\Users").unwrap(), r#""? C:\Users""#);
        assert_eq!(question(r"C:\Apps\firefox.exe", "cats").unwrap(), r#"-search "cats""#);
        assert_eq!(question(r"C:\Apps\other.exe", "cats"), None);
    }

    #[test]
    fn escapes_addresses() {
        assert_eq!(escaped("a b&é"), "a%20b%26%C3%A9");
    }
}
