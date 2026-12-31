//! The dock's own files, written so that a crash or a full disk cannot lose what the person chose.
use serde::{de::DeserializeOwned, Serialize};
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

/// What the file says, or the default without one. Keeps a copy of a file that it cannot read, because the next save
/// replaces the file.
pub fn load<T: DeserializeOwned + Default>(file: &Path) -> T {
    let Ok(text) = read(file) else { return T::default() };
    serde_json::from_slice(&text).unwrap_or_else(|_| {
        let _ = std::fs::copy(file, file.with_extension("unreadable.json"));
        T::default()
    })
}

/// Another program, such as a virus scanner or a backup, can hold the file for a moment. Taking that for no file would lose
/// what is in it with the next save.
fn read(file: &Path) -> std::io::Result<Vec<u8>> {
    const TRIES: u32 = 20;
    for _ in 1..TRIES {
        match std::fs::read(file) {
            Err(problem) if problem.kind() != ErrorKind::NotFound => sleep(Duration::from_millis(50)),
            answer => return answer,
        }
    }
    std::fs::read(file)
}

/// Replaces the file in one step, so that there is never half of it.
pub fn save(value: &impl Serialize, file: &Path) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = file.with_extension("new");
    let mut written = std::fs::File::create(&new)?;
    written.write_all(&serde_json::to_vec(value)?)?;
    written.sync_all()?; // Else a power cut right after the next step could leave an empty file.
    drop(written);
    std::fs::rename(new, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_a_file_that_another_program_holds() {
        use std::os::windows::fs::OpenOptionsExt;
        let file = std::env::temp_dir().join(format!("dockcraft-held-{}.json", std::process::id()));
        save(&[1u8, 2], &file).unwrap();
        let held = std::fs::File::options().read(true).share_mode(0).open(&file).unwrap();
        assert!(std::fs::read(&file).is_err());
        let other = std::thread::spawn(move || {
            sleep(Duration::from_millis(200));
            drop(held);
        });
        assert_eq!(load::<Vec<u8>>(&file), [1, 2]);
        other.join().unwrap();
        std::fs::remove_file(file).unwrap();
    }

    #[test]
    fn keeps_a_copy_of_a_file_it_cannot_read() {
        let folder = std::env::temp_dir().join(format!("dockcraft-saved-{}", std::process::id()));
        let file = folder.join("list.json");
        assert!(load::<Vec<u8>>(&file).is_empty(), "there is no file yet");
        save(&[1u8, 2], &file).unwrap();
        assert_eq!(load::<Vec<u8>>(&file), [1, 2]);
        std::fs::write(&file, "[1, 2").unwrap();
        assert!(load::<Vec<u8>>(&file).is_empty());
        save(&[3u8], &file).unwrap();
        assert_eq!(std::fs::read_to_string(folder.join("list.unreadable.json")).unwrap(), "[1, 2");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "nothing half written stays behind");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
