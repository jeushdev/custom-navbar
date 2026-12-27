//! Reads which apps are pinned in the Windows Start menu, through the export that Windows has for administrators.
use serde_json::Value;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// Leaves out pins of apps that aren't installed, which Windows adds as advertisements.
pub fn read(installed: &[(String, String)]) -> Vec<String> {
    let file = std::env::temp_dir().join(format!("dockcraft-pins-{}.json", std::process::id()));
    let text = export(&file);
    let _ = std::fs::remove_file(&file);
    text.and_then(|text| parse(&text, installed)).unwrap_or_default()
}

fn export(file: &Path) -> Option<Vec<u8>> {
    let command = format!("Export-StartLayout -Path '{}'", file.to_string_lossy().replace('\'', "''"));
    let mut export = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &command])
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .ok()?;
    let start = Instant::now();
    while export.try_wait().ok()?.is_none() {
        if start.elapsed() > Duration::from_secs(15) {
            let _ = export.kill();
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    std::fs::read(file).ok()
}

fn parse(text: &[u8], installed: &[(String, String)]) -> Option<Vec<String>> {
    let layout: Value = serde_json::from_slice(text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text)).ok()?;
    let mut pins: Vec<String> = vec![];
    for pin in layout.get("pinnedList")?.as_array()? {
        let Some(id) = pin.as_object().and_then(|pin| pin.values().next()).and_then(|id| id.as_str()) else { continue };
        let id = id.to_lowercase();
        // Desktop apps are listed by their shortcut.
        let shortcut = id.strip_suffix(".lnk").map(|path| path.rsplit('\\').next().unwrap_or(path));
        let app =
            installed.iter().find(|(key, name)| key.to_lowercase() == id || shortcut == Some(&name.to_lowercase()));
        if let Some((key, _)) = app.filter(|(key, _)| !pins.contains(key)) {
            pins.push(key.clone());
        }
    }
    Some(pins)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_apps_by_id_or_by_shortcut() {
        let installed = [("Brave", "Brave"), ("App!Id", "Photos"), ("X", "Other")]
            .map(|(key, name)| (key.to_string(), name.to_string()));
        let text = br#"{"pinnedList":[{"desktopAppLink":"%ALLUSERSPROFILE%\\Start Menu\\Brave.lnk"},{"packagedAppId":"app!id"},{"packagedAppId":"Advert!App"},{"packagedAppId":"App!Id"}]}"#;
        assert_eq!(parse(text, &installed).unwrap(), ["Brave", "App!Id"]);
        assert_eq!(parse(b"nonsense", &installed), None);
    }
}
