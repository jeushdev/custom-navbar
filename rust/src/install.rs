//! Puts the dock on a PC and takes it off again, for one person and without administrator rights.
use crate::claude_code::{self, Connection};
use crate::windows_list::windows_of_class;
use crate::{problems, registry, scene_files, settings};
use std::path::{Path, PathBuf};
use windows::core::{h, Interface, Result, HSTRING};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_ALL};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

const NAME: &str = "Dockcraft";
pub const PROGRAM: &str = "dockcraft.exe";
const RUN: &str = r"Microsoft\Windows\CurrentVersion\Run";
const APPS: &str = r"Microsoft\Windows\CurrentVersion\Uninstall\Dockcraft";
/// All that the dock writes beside its settings.
const OWN_FILES: [&str; 11] = [
    "settings.json",
    "settings.unreadable.json",
    "widgets.json",
    "widgets.unreadable.json",
    "claude-usage.json",
    claude_code::KEPT,
    problems::LOG,
    // Half written, if the PC went off in between.
    "settings.new",
    "settings.json.new",
    "widgets.new",
    "claude-usage.new",
];

/// Where everything goes. Tests have places of their own.
#[derive(Clone, Debug)]
pub struct Places {
    pub folder: PathBuf,
    shortcut: PathBuf,
    settings: PathBuf,
    claude: PathBuf,
    registry: String,
}

impl Places {
    pub fn usual() -> Self {
        let folder = |name: &str| std::env::var_os(name).map(PathBuf::from).unwrap_or_default();
        Places {
            folder: folder("LOCALAPPDATA").join(r"Programs\Dockcraft"),
            shortcut: folder("APPDATA").join(r"Microsoft\Windows\Start Menu\Programs\Dockcraft.lnk"),
            settings: settings::folder(),
            claude: claude_code::usual_folder(),
            registry: "Software".into(),
        }
    }

    /// Everything in this folder, with a part of the registry that nothing else reads.
    pub fn pretended(folder: &Path) -> Self {
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        Places {
            folder: folder.join("program"),
            shortcut: folder.join("Dockcraft.lnk"),
            settings: folder.into(),
            claude: folder.join("claude"),
            registry: format!(r"Software\Dockcraft tests\{name}"),
        }
    }

    /// Takes a test's part of the registry away.
    pub fn forget_pretended(folder: &Path) {
        registry::remove_key(&Self::pretended(folder).registry);
    }

    pub fn program(&self) -> PathBuf {
        self.folder.join(PROGRAM)
    }

    /// Whether this program is the installed one, not one that someone tries out from another folder.
    pub fn is_this_program(&self) -> bool {
        std::env::current_exe().is_ok_and(|path| path.as_os_str().eq_ignore_ascii_case(self.program().as_os_str()))
    }

    /// Also puts a newer version in place of an older one. Choices that were made before stay.
    pub fn install(&self, program: &[u8]) -> Result<()> {
        self.close_running();
        std::fs::create_dir_all(&self.folder)?;
        let new = self.folder.join("dockcraft.new");
        std::fs::write(&new, program)?;
        self.move_program_away(); // Claude Code may be running it right now, and a running program can only be renamed.
        std::fs::rename(&new, self.program())?;
        self.make_shortcut()?;
        let (key, path) = (self.key(APPS), self.program().to_string_lossy().into_owned());
        for (name, text) in [
            ("DisplayName", NAME),
            ("DisplayVersion", env!("CARGO_PKG_VERSION")),
            ("DisplayIcon", &path),
            ("Publisher", "jeushdev"),
            ("URLInfoAbout", env!("CARGO_PKG_REPOSITORY")),
            ("HelpLink", concat!(env!("CARGO_PKG_REPOSITORY"), "/issues")),
            ("InstallLocation", &self.folder.to_string_lossy()),
            ("UninstallString", &format!("\"{path}\" --uninstall")),
        ] {
            registry::write(&key, name, text)?;
        }
        registry::write_number(&key, "EstimatedSize", (program.len() / 1024) as u32)?;
        registry::write_number(&key, "NoModify", 1)?;
        registry::write_number(&key, "NoRepair", 1)
    }

    pub fn remove(&self, with_settings: bool) -> Result<()> {
        self.close_running();
        if let Some(connection) = self.claude() {
            connection.set(false)?; // Else Claude Code would look for a program that is gone.
        }
        self.set_starts_with_windows(false)?;
        let _ = std::fs::remove_file(&self.shortcut);
        self.move_program_away();
        let _ = std::fs::remove_file(self.folder.join("dockcraft.new"));
        let _ = std::fs::remove_dir(&self.folder); // Stays if someone put something else in it.
        if with_settings {
            for file in OWN_FILES {
                let _ = std::fs::remove_file(self.settings.join(file));
            }
            scene_files::delete_all(&scene_files::folder(&self.settings.join("settings.json")));
            let _ = std::fs::remove_dir(&self.settings);
        }
        registry::remove_key(&self.key(APPS));
        Ok(())
    }

    /// The installed program can't delete itself while it runs, but it can go to the folder for temporary files, which
    /// Windows cleans up.
    fn move_program_away(&self) {
        let program = self.program();
        if program.exists() && std::fs::remove_file(&program).is_err() {
            let old =
                std::env::temp_dir().join(format!("dockcraft-old-{}-{}.tmp", std::process::id(), crate::usage::now()));
            if std::fs::rename(&program, old).is_err() {
                let _ =
                    std::fs::rename(&program, self.folder.join(format!("dockcraft-old-{}.tmp", crate::usage::now())));
                // On another drive.
            }
        }
    }

    /// Lets the installed dock end by itself, so that it gives the taskbar back. Other docks stay.
    fn close_running(&self) {
        let program = self.program().to_string_lossy().to_lowercase();
        for window in windows_of_class("Dockcraft") {
            if window.title() != "Dockcraft" || window.process_path().is_none_or(|path| path.to_lowercase() != program)
            {
                continue;
            }
            unsafe {
                let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, window.process()) else { continue };
                let _ = PostMessageW(window.handle(), WM_CLOSE, None, None);
                WaitForSingleObject(process, 8000);
                let _ = CloseHandle(process);
            }
        }
    }

    fn make_shortcut(&self) -> Result<()> {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_ALL)?;
            link.SetPath(&HSTRING::from(self.program().as_path()))?;
            link.SetWorkingDirectory(&HSTRING::from(self.folder.as_path()))?;
            link.SetDescription(h!("A glass dock with pixel scenery"))?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(self.shortcut.as_path()), true)
        }
    }

    fn key(&self, name: &str) -> String {
        format!(r"{}\{name}", self.registry)
    }

    pub fn starts_with_windows(&self) -> bool {
        registry::read(&self.key(RUN), NAME).is_some()
    }

    pub fn set_starts_with_windows(&self, on: bool) -> Result<()> {
        if on {
            return registry::write(&self.key(RUN), NAME, &format!("\"{}\"", self.program().display()));
        }
        registry::remove(&self.key(RUN), NAME);
        Ok(())
    }

    pub fn claude(&self) -> Option<Connection> {
        Connection::find(&self.claude, &self.settings, &self.program())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

    #[test]
    fn installs_updates_and_leaves_nothing_behind() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let folder = std::env::temp_dir().join(format!("dockcraft-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("claude")).unwrap();
        let places = Places::pretended(&folder);
        places.install(b"old").unwrap();
        places.set_starts_with_windows(true).unwrap();
        places.claude().unwrap().set(true).unwrap();
        places.install(b"new").unwrap();
        assert_eq!(std::fs::read(places.program()).unwrap(), b"new");
        // Windows writes the full name into the shortcut, even if the folder was given by its short one, such as RUNNER~1.
        let target = crate::files::target_of(&places.shortcut).unwrap();
        assert_eq!(std::fs::canonicalize(target).unwrap(), std::fs::canonicalize(places.program()).unwrap());
        assert!(places.starts_with_windows() && places.claude().unwrap().is_on(), "an update keeps the choices");
        assert_eq!(
            registry::read(&places.key(APPS), "UninstallString").unwrap(),
            format!("\"{}\" --uninstall", places.program().display())
        );

        std::fs::write(folder.join("settings.json"), "{}").unwrap();
        std::fs::write(folder.join("mine.txt"), "").unwrap();
        let scenes = folder.join("scenes");
        std::fs::create_dir_all(&scenes).unwrap();
        std::fs::write(scenes.join("reef.dockscene.json"), "").unwrap();
        places.remove(false).unwrap();
        assert!(
            scenes.exists()
                && folder.join("settings.json").exists()
                && !places.folder.exists()
                && !places.shortcut.exists()
        );
        assert!(
            !places.starts_with_windows()
                && !places.claude().unwrap().is_on()
                && registry::read(&places.key(APPS), "DisplayName").is_none()
        );
        places.remove(true).unwrap();
        assert!(
            !scenes.exists() && !folder.join("settings.json").exists() && folder.join("mine.txt").exists(),
            "only what is the dock's own goes"
        );
        Places::forget_pretended(&folder);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
