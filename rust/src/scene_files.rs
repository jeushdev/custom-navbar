//! The scenes that people made, each a file in `scenes` beside the settings. A file that can't be read is left out and never
//! stops anything.
use crate::design::Design;
use std::path::{Path, PathBuf};

const ENDING: &str = ".dockscene.json";
/// More than any scene needs. Larger files are not even read.
const LARGEST: u64 = 100_000;

pub fn folder(settings_file: &Path) -> PathBuf {
    settings_file.with_file_name("scenes")
}

/// A scene with the name of its file, without the ending.
pub type Kept = (String, Design);

/// All scenes that can be read, by name.
pub fn list(folder: &Path) -> Vec<Kept> {
    let Ok(files) = std::fs::read_dir(folder) else { return vec![] };
    let mut scenes: Vec<Kept> = files
        .flatten()
        .filter_map(|file| {
            let id = file.file_name().to_str()?.strip_suffix(ENDING)?.to_string();
            let design = load(folder, &id).ok()?;
            Some((id, design))
        })
        .collect();
    scenes.sort_by_key(|(id, design)| (design.name.to_lowercase(), id.clone()));
    scenes
}

/// The id comes from the settings, so it may not lead out of the folder.
fn file(folder: &Path, id: &str) -> Option<PathBuf> {
    let is_plain = !id.is_empty() && !id.contains(['/', '\\', ':']);
    is_plain.then(|| folder.join(format!("{id}{ENDING}")))
}

pub fn load(folder: &Path, id: &str) -> Result<Design, String> {
    const MISSING: &str = "The file of this scene is gone.";
    let file = file(folder, id).ok_or(MISSING)?;
    if std::fs::metadata(&file).map_err(|_| MISSING)?.len() > LARGEST {
        return Err("This file is too large to be a scene.".into());
    }
    Design::read(&String::from_utf8_lossy(&std::fs::read(file).map_err(|_| MISSING)?))
}

/// Replaces the file in one step, so that there is never half of a scene.
pub fn save(folder: &Path, id: &str, design: &Design) -> std::io::Result<PathBuf> {
    let file = file(folder, id).ok_or(std::io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(folder)?;
    let new = file.with_extension("new");
    std::fs::write(&new, design.text())?;
    std::fs::rename(new, &file)?;
    Ok(file)
}

pub fn path(folder: &Path, id: &str) -> Option<PathBuf> {
    file(folder, id)
}

pub fn delete(folder: &Path, id: &str) {
    let _ = file(folder, id).map(std::fs::remove_file); // One that is gone already is fine too.
}

/// Takes all scenes away, also those that can't be read. Whatever else is in the folder stays.
pub fn delete_all(folder: &Path) {
    for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if name.ends_with(ENDING) || name.ends_with(".dockscene.new") {
            let _ = std::fs::remove_file(file.path());
        }
    }
    let _ = std::fs::remove_dir(folder);
}

/// A name for the file of a new scene that no other file has.
pub fn new_id(folder: &Path, name: &str) -> String {
    let words: Vec<String> = name
        .to_lowercase()
        .split(|letter: char| !letter.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(String::from)
        .collect();
    // Windows keeps names such as "con" for itself, even with an ending.
    let start = if words.is_empty() { "scene".into() } else { format!("scene-{}", words.join("-")) };
    let is_free = |id: &String| file(folder, id).is_some_and(|file| !file.exists());
    std::iter::once(start.clone()).chain((2..).map(|i| format!("{start}-{i}"))).find(is_free).unwrap_or(start)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starters::STARTERS;

    #[test]
    fn keeps_scenes_and_leaves_out_what_is_broken() {
        let folder = std::env::temp_dir().join(format!("dockcraft-scenes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        assert!(list(&folder).is_empty(), "there is no folder yet");
        let [moon, reef] = [2, 0].map(|i: usize| Design::from(&STARTERS[i]));
        for design in [&moon, &reef, &reef] {
            save(&folder, &new_id(&folder, &design.name), design).unwrap();
        }
        std::fs::write(folder.join("half.dockscene.json"), &reef.text()[..300]).unwrap();
        std::fs::write(folder.join("huge.dockscene.json"), " ".repeat(200_000)).unwrap();
        std::fs::write(folder.join("letters.dockscene.json"), [0xFF, 0xFE, 0x00]).unwrap();
        std::fs::write(folder.join("notes.txt"), reef.text()).unwrap();
        let names: Vec<String> = list(&folder).into_iter().map(|(id, _)| id).collect();
        assert_eq!(names, ["scene-coral-reef", "scene-coral-reef-2", "scene-moon-base"]);
        assert_eq!(load(&folder, "scene-moon-base"), Ok(moon));
        for wrong in ["half", "huge", "letters", "gone", "", "..\\settings", "C:\\x"] {
            assert!(load(&folder, wrong).is_err(), "{wrong}");
        }
        delete(&folder, "scene-moon-base");
        delete(&folder, "scene-moon-base");
        assert_eq!(list(&folder).len(), 2);
        assert_eq!(new_id(&folder, "東京"), "scene");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
