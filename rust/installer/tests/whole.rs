//! Installs with the finished installer into a folder for temporary files, tries the installed dock out and removes it:
//! run build.ps1, then cargo test -- --ignored
use dockcraft::install::{Places, PROGRAM};
use dockcraft::testing::{use_installer, Driver};
use std::path::Path;

const RETURN: u16 = 0x0D;
const TAB: u16 = 0x09;

#[test]
#[ignore = "shows the installer on the screen and needs the finished one"]
fn installs_starts_and_removes() {
    let setup =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("out/Dockcraft-Setup-{}.exe", env!("CARGO_PKG_VERSION")));
    let folder = Driver::new_folder("whole");
    let places = Places::pretended(&folder);
    for _ in 0..2 {
        // The second time is an update.
        assert!(use_installer(&setup, &[], &folder, Driver::usual_area(), &[RETURN]).wait().unwrap().success());
        assert!(places.program().ends_with(PROGRAM) && std::fs::metadata(places.program()).unwrap().len() > 1_000_000);
    }
    let mut dock = Driver::start_in(folder.clone(), &places.program(), Driver::usual_area(), 0, 0);
    dock.until("the setup for someone new opens", |dock| dock.sees("Dockcraft Customize"));
    assert!(use_installer(&places.program(), &["--uninstall"], &folder, dock.area, &[TAB, TAB, TAB, RETURN, RETURN])
        .wait()
        .unwrap()
        .success());
    assert!(!places.folder.exists() && dock.process.try_wait().unwrap().is_some());
}
