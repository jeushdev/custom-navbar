//! Connects the dock to Claude Code, which tells its status line command how much of the plan is used. Claude Code allows one
//! such command, so the one that was there before is kept: it still runs, and it comes back when the person disconnects.
use serde_json::{json, Map, Value};
use std::io::{Error, ErrorKind, Result};
use std::path::{Path, PathBuf};

pub const OPTION: &str = "--claude-statusline";
/// Beside the settings of the dock: the status line from before, or null.
pub const KEPT: &str = "claude-status-line.json";

pub struct Connection {
    settings: PathBuf,
    kept: PathBuf,
    command: String,
}

impl Connection {
    /// None if this person doesn't use Claude Code.
    pub fn find(claude_folder: &Path, dock_settings: &Path, program: &Path) -> Option<Self> {
        let command = format!("{} {OPTION}", for_all_shells(program, &home())?);
        claude_folder.is_dir().then(|| Connection {
            settings: claude_folder.join("settings.json"),
            kept: dock_settings.join(KEPT),
            command,
        })
    }

    fn read(&self) -> Result<Map<String, Value>> {
        match std::fs::read(&self.settings) {
            Ok(text) => serde_json::from_slice(text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&text))
                .map_err(|problem| Error::new(ErrorKind::InvalidData, problem)),
            Err(problem) if problem.kind() == ErrorKind::NotFound => Ok(Map::new()),
            Err(problem) => Err(problem),
        }
    }

    pub fn is_on(&self) -> bool {
        self.read().is_ok_and(|all| {
            all.get("statusLine").and_then(|line| line.get("command")).and_then(Value::as_str) == Some(&self.command)
        })
    }

    /// Changes nothing but the status line. If the file can't be understood, it stays as it is.
    pub fn set(&self, on: bool) -> Result<()> {
        if on == self.is_on() {
            return Ok(());
        }
        let mut all = self.read()?;
        if on {
            let line = json!({ "type": "command", "command": self.command });
            let before = all.insert("statusLine".into(), line).unwrap_or(Value::Null);
            if let Some(folder) = self.kept.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(&self.kept, before.to_string())?;
        } else {
            let before = std::fs::read(&self.kept)
                .ok()
                .and_then(|text| serde_json::from_slice(&text).ok())
                .unwrap_or(Value::Null);
            if before.is_null() {
                all.shift_remove("statusLine");
            } else {
                all.insert("statusLine".into(), before);
            }
        }
        // Written beside it first, so that a full disk can't leave half a file.
        let new = self.settings.with_extension("json.dockcraft-new");
        std::fs::write(&new, serde_json::to_string_pretty(&all)? + "\n")?;
        std::fs::rename(&new, &self.settings)?;
        if !on {
            let _ = std::fs::remove_file(&self.kept);
        }
        Ok(())
    }
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default()
}

/// Where Claude Code keeps its settings.
pub fn usual_folder() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR").map_or_else(|| home().join(".claude"), PathBuf::from)
}

/// Claude Code uses Git Bash or PowerShell, which agree on neither quotes nor backslashes. Both know ~ for the person's
/// folder, whose name may have spaces. None for a place that has no way to write it for both.
fn for_all_shells(program: &Path, home: &Path) -> Option<String> {
    let path = program
        .strip_prefix(home)
        .map_or_else(|_| program.to_string_lossy().into_owned(), |rest| format!("~/{}", rest.to_string_lossy()));
    let is_plain = path.chars().all(|c| c.is_alphanumeric() || r"~\/:._-".contains(c));
    is_plain.then(|| path.replace('\\', "/"))
}

/// The command that Claude Code ran before the dock was connected.
pub fn kept_command(dock_settings: &Path) -> Option<String> {
    let line: Value = serde_json::from_slice(&std::fs::read(dock_settings.join(KEPT)).ok()?).ok()?;
    Some(line.get("command")?.as_str()?.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection(name: &str, text: Option<&str>) -> (Connection, PathBuf) {
        let folder = std::env::temp_dir().join(format!("dockcraft-claude-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("claude")).unwrap();
        if let Some(text) = text {
            std::fs::write(folder.join(r"claude\settings.json"), text).unwrap();
        }
        (
            Connection::find(&folder.join("claude"), &folder.join("dock"), Path::new(r"C:\Apps\dockcraft.exe"))
                .unwrap(),
            folder,
        )
    }

    #[test]
    fn keeps_the_other_settings_and_the_old_command() {
        let text = "{\n  \"model\": \"x\",\n  \"statusLine\": {\n    \"type\": \"command\",\n    \"command\": \"~/line.sh\",\n    \"padding\": 0\n  },\n  \"env\": {}\n}\n";
        let (connection, folder) = connection("old", Some(text));
        connection.set(true).unwrap();
        connection.set(true).unwrap(); // Twice must not keep its own command.
        let now = std::fs::read_to_string(&connection.settings).unwrap();
        assert!(
            connection.is_on()
                && now.contains(r#""command": "C:/Apps/dockcraft.exe --claude-statusline""#)
                && now.find("model") < now.find("statusLine"),
            "{now}"
        );
        assert_eq!(kept_command(&folder.join("dock")).as_deref(), Some("~/line.sh"));
        connection.set(false).unwrap();
        assert_eq!(
            (
                std::fs::read_to_string(&connection.settings).unwrap().as_str(),
                connection.is_on(),
                connection.kept.exists()
            ),
            (text, false, false)
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn works_without_settings_and_leaves_broken_ones_alone() {
        let (connection, folder) = self::connection("none", None);
        connection.set(true).unwrap();
        assert!(connection.is_on() && kept_command(&folder.join("dock")).is_none());
        connection.set(false).unwrap();
        assert_eq!(std::fs::read_to_string(&connection.settings).unwrap(), "{}\n");
        std::fs::write(&connection.settings, "{ // mine\n}").unwrap();
        assert!(
            connection.set(true).is_err() && std::fs::read_to_string(&connection.settings).unwrap() == "{ // mine\n}"
        );
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn writes_paths_for_both_shells() {
        let home = Path::new(r"C:\Users\Ann Lee");
        assert_eq!(for_all_shells(&home.join(r"AppData\Dock\d.exe"), home).unwrap(), "~/AppData/Dock/d.exe");
        assert_eq!(for_all_shells(Path::new(r"D:\My Apps\d.exe"), home), None);
    }
}
