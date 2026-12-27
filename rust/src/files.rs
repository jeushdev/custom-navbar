//! Finds files through what Windows already keeps: its list of recent files and its search index.
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use windows::core::{Interface, Result, BSTR, GUID, HSTRING, PCWSTR, VARIANT};
use windows::Win32::System::Com::*;

use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

#[derive(Clone, Debug, PartialEq)]
pub struct RecentFile {
    pub path: String,
    pub used: SystemTime,
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default()
}

pub fn recent_folder() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join(r"Microsoft\Windows\Recent")
}

/// The files used last, from the shortcuts that Windows makes for them.
pub fn recent(count: usize) -> Vec<RecentFile> {
    let Ok(folder) = std::fs::read_dir(recent_folder()) else { return vec![] };
    let mut links: Vec<(SystemTime, PathBuf)> = folder
        .flatten()
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|kind| kind.eq_ignore_ascii_case("lnk")))
        .filter_map(|path| Some((path.metadata().ok()?.modified().ok()?, path)))
        .collect();
    links.sort_by(|a, b| b.cmp(a));
    let mut found: Vec<RecentFile> = vec![];
    for (used, link) in links.into_iter().take(60) {
        let Ok(path) = target_of(&link) else { continue };
        // Asking for a file on a network drive can hang for a long time.
        if path.starts_with(r"\\")
            || !Path::new(&path).is_file()
            || found.iter().any(|file| file.path.eq_ignore_ascii_case(&path))
        {
            continue;
        }
        found.push(RecentFile { path, used });
        if found.len() == count {
            break;
        }
    }
    found
}

pub fn target_of(link: &Path) -> Result<String> {
    unsafe {
        let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_ALL)?;
        shortcut.cast::<IPersistFile>()?.Load(&HSTRING::from(link), STGM_READ)?;
        let mut path = [0u16; 1024];
        shortcut.GetPath(&mut path, std::ptr::null_mut(), 0)?;
        let end = path.iter().position(|letter| *letter == 0).unwrap_or(path.len());
        Ok(String::from_utf16_lossy(&path[..end]))
    }
}

const PROGRAM_FOLDERS: [&str; 11] = [
    "appdata",
    "node_modules",
    "site-packages",
    "venv",
    "venvs",
    "bin",
    "obj",
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
];

/// Skips places full of files that programs made.
fn is_made_by_programs(path: &str) -> bool {
    path.split('\\')
        .any(|folder| folder.starts_with(['.', '$']) || PROGRAM_FOLDERS.contains(&folder.to_lowercase().as_str()))
}

/// Finds files and folders with words starting with those in the text, the latest first. It fails if Windows' file index
/// is turned off or busy.
pub fn search(text: &str, count: usize) -> Result<Vec<String>> {
    let Some(filter) = filter(text) else { return Ok(vec![]) };
    let index = Scripted::new("ADODB.Connection")?;
    index.call("Open", &["Provider=Search.CollatorDSO;Extended Properties='Application=Windows';".into()])?;
    let query = format!("SELECT TOP 400 System.ItemPathDisplay FROM SystemIndex WHERE SCOPE='file:' AND {filter} ORDER BY System.DateModified DESC");
    let found = index.call("Execute", &[query.as_str().into()]).and_then(|rows| read_rows(&Scripted::from(rows)?));
    let _ = index.call("Close", &[]);
    let mut found = found?;
    let home = home().to_string_lossy().to_lowercase();
    found.sort_by_key(|path| !path.to_lowercase().starts_with(&home)); // The person's own files first.
    found.truncate(count);
    Ok(found)
}

fn filter(text: &str) -> Option<String> {
    let only_words: String = text.chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let parts: Vec<String> =
        only_words.split_whitespace().map(|word| format!("CONTAINS(System.FileName, '\"{word}*\"')")).collect();
    (!parts.is_empty()).then(|| parts.join(" AND "))
}

fn read_rows(rows: &Scripted) -> Result<Vec<String>> {
    let mut found = vec![];
    let path = Scripted::from(Scripted::from(rows.get("Fields", &[])?)?.get("Item", &[0.into()])?)?;
    while !bool::try_from(&rows.get("EOF", &[])?)? {
        // An empty value has no text.
        let path = BSTR::try_from(&path.get("Value", &[])?).unwrap_or_default().to_string();
        if !path.is_empty() && !is_made_by_programs(&path) && !path.to_lowercase().ends_with(".lnk") {
            found.push(path);
        }
        rows.call("MoveNext", &[])?;
    }
    Ok(found)
}

/// The folder a file is in, without the person's own folder in front.
pub fn folder_of(path: &str) -> String {
    let folder = Path::new(path).parent().unwrap_or(Path::new(""));
    folder.strip_prefix(home()).unwrap_or(folder).to_string_lossy().into_owned()
}

/// An object made for scripts, whose parts are found by their name.
struct Scripted(IDispatch);

impl Scripted {
    fn new(name: &str) -> Result<Self> {
        unsafe { Ok(Scripted(CoCreateInstance(&CLSIDFromProgID(&HSTRING::from(name))?, None, CLSCTX_ALL)?)) }
    }

    fn from(value: VARIANT) -> Result<Self> {
        IDispatch::try_from(&value).map(Scripted)
    }

    fn call(&self, name: &str, arguments: &[VARIANT]) -> Result<VARIANT> {
        self.invoke(name, arguments, DISPATCH_METHOD)
    }

    fn get(&self, name: &str, arguments: &[VARIANT]) -> Result<VARIANT> {
        self.invoke(name, arguments, DISPATCH_PROPERTYGET)
    }

    fn invoke(&self, name: &str, arguments: &[VARIANT], kind: DISPATCH_FLAGS) -> Result<VARIANT> {
        unsafe {
            let wide = HSTRING::from(name);
            let mut id = 0;
            self.0.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(wide.as_ptr()), 1, 0, &mut id)?;
            let mut backwards: Vec<VARIANT> = arguments.iter().rev().cloned().collect(); // As scripts want it.
            let given =
                DISPPARAMS { rgvarg: backwards.as_mut_ptr(), cArgs: backwards.len() as u32, ..Default::default() };
            let mut answer = VARIANT::default();
            self.0.Invoke(id, &GUID::zeroed(), 0, kind, &given, Some(&mut answer), None, None)?;
            Ok(answer)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_filter_that_only_has_words() {
        assert_eq!(
            filter(" a'b\" ").unwrap(),
            "CONTAINS(System.FileName, '\"a*\"') AND CONTAINS(System.FileName, '\"b*\"')"
        );
        assert_eq!(filter("'; --"), None);
    }

    #[test]
    fn skips_what_programs_made() {
        assert!(is_made_by_programs(r"C:\Users\Me\AppData\x.txt") && is_made_by_programs(r"C:\code\.git\config"));
        assert!(!is_made_by_programs(r"C:\Users\Me\Documents\binary.txt"));
    }

    /// Only counts, so no name of a file ends up in a log.
    #[test]
    #[ignore = "reads this PC's file index"]
    fn reads_the_index_and_recent_files() {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
        let found = search("read", 5).unwrap();
        println!("index {} files, recent {} files", found.len(), recent(6).len());
        assert!(!found.is_empty());
    }
}
