//! The files an app had open lately, as Windows remembers them for the app's entry in the taskbar.
use windows::core::{Interface, Result, HSTRING, PWSTR};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::{
    ApplicationDocumentLists, IApplicationDocumentLists, IShellItem, ShellExecuteW, ADLT_RECENT, SIGDN,
    SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const MOST: u32 = 10;

/// The name and the path of each, the newest first. Empty for an app that Windows only knows by its file.
pub fn files_of(app: &str) -> Vec<(String, String)> {
    if app.contains(":\\") {
        vec![]
    } else {
        read(app).unwrap_or_default()
    }
}

fn read(app: &str) -> Result<Vec<(String, String)>> {
    unsafe {
        let lists: IApplicationDocumentLists = CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_ALL)?;
        lists.SetAppID(&HSTRING::from(app))?;
        let files: IObjectArray = lists.GetList(ADLT_RECENT, MOST)?;
        let name = |item: &IShellItem, kind: SIGDN| -> Option<String> {
            let text: PWSTR = item.GetDisplayName(kind).ok()?;
            let copy = text.to_string().ok();
            CoTaskMemFree(Some(text.0 as _));
            copy
        };
        Ok((0..files.GetCount()?)
            .filter_map(|i| files.GetAt::<windows::core::IUnknown>(i).ok()?.cast::<IShellItem>().ok())
            .filter_map(|item| Some((name(&item, SIGDN_NORMALDISPLAY)?, name(&item, SIGDN_FILESYSPATH)?)))
            .collect())
    }
}

/// Opens a file in this app. Apps from the Store can't be handed a file this way, so there the usual app for it opens.
pub fn open(app: &str, file: &str) {
    if app.contains('!') {
        return crate::search::open(file);
    }
    let (app, file) = (HSTRING::from(format!("shell:AppsFolder\\{app}")), HSTRING::from(format!("\"{file}\"")));
    unsafe { ShellExecuteW(None, windows::core::h!("open"), &app, &file, None, SW_SHOWNORMAL) };
}
