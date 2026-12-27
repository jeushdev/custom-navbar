//! What the person chose, in the same file and format as the C# dock, so that either one can take over from the other.
use crate::look::{Look, Piece};
use crate::saved;
use crate::scene::{DockEdge, SceneKind};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// Every Windows has it.
pub const EXPLORER: &str = "Microsoft.Windows.Explorer";
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BarSpot {
    BottomRight,
    TopRight,
    TopMiddle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Settings {
    pub edge: DockEdge,
    /// What Windows calls the screen that the dock was dragged to. None for the main one.
    #[serde(deserialize_with = "text_or_none", skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    pub scene: SceneKind,
    /// The file of a scene that somebody made, shown in place of the other one for as long as it can be read.
    #[serde(deserialize_with = "text_or_none", skip_serializing_if = "Option::is_none")]
    pub own_scene: Option<String>,
    pub pinned: Vec<String>,
    /// The apps pinned in the Start panel. None until the panel first opens and copies the ones from Windows.
    pub start_pinned: Option<Vec<String>>,
    pub windows_key_opens_panel: bool,
    pub alt_tab_opens_switcher: bool,
    pub hide_taskbar: bool,
    /// The taskbar's own auto-hide setting, kept only while the dock is hiding it.
    pub taskbar_state_before: Option<i32>,
    pub show_status_bar: bool,
    pub big_status_bar: bool,
    pub status_bar_spot: BarSpot,
    #[serde(deserialize_with = "look_or_original")]
    pub look: Look,
    /// Settings that only the other dock knows.
    #[serde(flatten)]
    others: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            edge: DockEdge::Bottom,
            screen: None,
            scene: SceneKind::Snow,
            own_scene: None,
            pinned: vec![EXPLORER.into()],
            start_pinned: None,
            windows_key_opens_panel: true,
            alt_tab_opens_switcher: true,
            hide_taskbar: false,
            taskbar_state_before: None,
            look: Look::default(),
            show_status_bar: true,
            big_status_bar: false,
            status_bar_spot: BarSpot::BottomRight,
            others: Map::new(),
        }
    }
}

/// A look from a newer version may have choices that this one doesn't know. That must not lose the other settings.
fn look_or_original<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Look, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(from)?).unwrap_or_default())
}

fn text_or_none<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<String>, D::Error> {
    Ok(Value::deserialize(from)?.as_str().map(String::from))
}

pub fn folder() -> PathBuf {
    home().join(".dockcraft")
}

/// Where the C# dock keeps its settings. This dock only reads there.
fn csharp_folder() -> PathBuf {
    home().join(".custom-dock")
}

fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").expect("Windows always sets USERPROFILE").into()
}

/// Starts out with a copy of the C# dock's settings, if this dock has none of its own yet.
pub fn take_over() {
    let _ = copy_once(&csharp_folder(), &folder()); // Without them it starts as for someone new.
}

fn copy_once(from: &Path, to: &Path) -> std::io::Result<()> {
    let (old, new) = (from.join("settings.json"), to.join("settings.json"));
    if new.exists() || !old.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    // Copied beside it first, so that a full disk can't leave half a file.
    let part = to.join("settings.json.new");
    std::fs::copy(old, &part)?;
    std::fs::rename(part, new)
}

/// What Claude Code told last about the plan usage. It may still tell the C# dock, so the newer file counts.
pub fn usage_file() -> PathBuf {
    newer(folder().join("claude-usage.json"), csharp_folder().join("claude-usage.json"))
}

fn newer(own: PathBuf, other: PathBuf) -> PathBuf {
    let written = |file: &Path| std::fs::metadata(file).and_then(|data| data.modified()).ok();
    if written(&other) > written(&own) {
        other
    } else {
        own
    }
}

impl Settings {
    /// Takes no keys from Windows until the person asks for it.
    pub fn for_new_person(uses_claude: bool) -> Self {
        let hidden = if uses_claude { vec![] } else { vec![Piece::Usage] };
        Settings {
            windows_key_opens_panel: false,
            alt_tab_opens_switcher: false,
            look: Look { hidden, ..Look::default() },
            ..Settings::default()
        }
    }

    /// The person's settings, or the usual ones if there is no readable file.
    pub fn load(file: &Path) -> Self {
        saved::load(file)
    }

    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        saved::save(self, file)
    }
}

/// The C# dock writes these choices as numbers.
macro_rules! as_number {
    ($kind:ty: $($value:ident = $number:literal),+) => {
        impl Serialize for $kind {
            fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
                to.serialize_u8(match self { $(Self::$value => $number),+ })
            }
        }
        impl<'de> Deserialize<'de> for $kind {
            fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
                match u8::deserialize(from)? {
                    $($number => Ok(Self::$value),)+
                    other => Err(serde::de::Error::custom(format!("unknown choice {other}"))),
                }
            }
        }
    };
}
as_number!(SceneKind: Snow = 0, Grass = 1, CherryBlossom = 2);
as_number!(BarSpot: BottomRight = 0, TopRight = 1, TopMiddle = 2);
as_number!(DockEdge: Bottom = 0, Top = 1, Left = 2, Right = 3);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_the_settings_of_the_csharp_dock_once() {
        let folder = std::env::temp_dir().join(format!("dockcraft-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (old, own) = (folder.join("old"), folder.join("own"));
        std::fs::create_dir_all(&old).unwrap();
        copy_once(&old, &own).unwrap();
        assert!(!own.exists(), "there is nothing to copy for someone new");
        std::fs::write(old.join("settings.json"), r#"{"Scene":1}"#).unwrap();
        copy_once(&old, &own).unwrap();
        std::fs::write(old.join("settings.json"), r#"{"Scene":2}"#).unwrap();
        copy_once(&old, &own).unwrap();
        assert_eq!(std::fs::read_to_string(own.join("settings.json")).unwrap(), r#"{"Scene":1}"#);

        let (mine, theirs) = (own.join("claude-usage.json"), old.join("claude-usage.json"));
        assert_eq!(newer(mine.clone(), theirs.clone()), mine);
        std::fs::write(&theirs, "").unwrap();
        assert_eq!(newer(mine.clone(), theirs.clone()), theirs);
        std::fs::write(&mine, "").unwrap();
        std::fs::File::options().write(true).open(&theirs).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
        assert_eq!(newer(mine.clone(), theirs), mine);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn keeps_a_file_of_the_csharp_dock_as_it_is() {
        let text = r#"{"Edge":3,"Scene":2,"Pinned":["Brave"],"StartPinned":null,"WindowsKeyOpensPanel":false,"AltTabOpensSwitcher":true,"HideTaskbar":true,"TaskbarStateBefore":2,"ShowStatusBar":false,"BigStatusBar":true,"StatusBarSpot":2,"Unknown":1}"#;
        let settings: Settings = serde_json::from_str(text).unwrap();
        assert_eq!(
            (settings.edge, settings.scene, settings.taskbar_state_before),
            (DockEdge::Right, SceneKind::CherryBlossom, Some(2))
        );
        let value = |text: &str| serde_json::from_str::<Value>(text).unwrap();
        let mut saved = value(&serde_json::to_string(&settings).unwrap());
        saved.as_object_mut().unwrap().remove("Look");
        assert_eq!(saved, value(text));
    }

    #[test]
    fn an_unknown_look_loses_nothing_else() {
        let settings: Settings = serde_json::from_str(r#"{"Pinned":["Brave"],"Look":{"Tint":"Gold"}}"#).unwrap();
        assert_eq!((settings.pinned, settings.look), (vec!["Brave".to_string()], Look::default()));
        let settings: Settings = serde_json::from_str(r#"{"Look":{"Tint":"Plum"}}"#).unwrap();
        assert_eq!(settings.look, Look { tint: crate::look::Tint::Plum, ..Look::default() });
    }

    #[test]
    fn keeps_a_copy_of_settings_it_cannot_read() {
        assert_eq!(Settings::load(Path::new("no such file")), Settings::default());
        let folder = std::env::temp_dir().join(format!("dockcraft-unreadable-{}", std::process::id()));
        let file = folder.join("settings.json");
        Settings { hide_taskbar: true, ..Settings::default() }.save(&file).unwrap();
        assert!(Settings::load(&file).hide_taskbar);
        std::fs::write(&file, "{ broken").unwrap();
        assert_eq!(Settings::load(&file), Settings::default());
        assert_eq!(std::fs::read_to_string(folder.join("settings.unreadable.json")).unwrap(), "{ broken");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
