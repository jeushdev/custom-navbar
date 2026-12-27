//! Prints only counts and yes or no about what the dock reads, never names or titles. Shows no window.
use dockcraft::{
    apps::{self, Apps, StartMenu},
    newcomer, settings, status, usage,
    windows_list::Window,
};
use std::time::Instant;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

fn main() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
    let folder = settings::folder();
    let settings = settings::Settings::load(&folder.join("settings.json"));
    println!(
        "settings   {:?} {:?}, {} pinned, taskbar hidden: {}",
        settings.edge,
        settings.scene,
        settings.pinned.len(),
        settings.hide_taskbar
    );
    let start = Instant::now();
    let menu = StartMenu::load().expect("the Start menu's list could not be read");
    println!("start menu {} apps in {} ms", menu.apps.len(), start.elapsed().as_millis());
    let browser = apps::default_browser();
    println!(
        "browser    found: {}, in the start menu: {}",
        browser.is_some(),
        browser.is_some_and(|path| menu.app_at(&path).is_some())
    );
    println!("newcomer   would start with {} apps", newcomer::find(&menu).len());
    let mut apps = Apps::default();
    apps.set_start_menu(menu);
    for round in ["first", "second"] {
        let start = Instant::now();
        let items = apps.list(&settings.pinned, Window::foreground());
        println!("apps       {} shown, {} open, {} windows, {} without icon, {} without name, {} active ({round} time {} ms)", items.len(),
            items.iter().filter(|i| !i.windows.is_empty()).count(), items.iter().map(|i| i.windows.len()).sum::<usize>(),
            items.iter().filter(|i| i.icon.is_none()).count(), items.iter().filter(|i| i.name.is_empty()).count(),
            items.iter().filter(|i| i.is_active).count(), start.elapsed().as_millis());
    }
    println!("battery    {:?}", status::battery());
    println!("network    {:?}", status::network().map(|n| (n.bars, n.is_wifi)));
    println!("music      {:?}", status::Media::new().map(|media| media.track().map(|t| t.is_playing)));
    println!("usage      read: {}", usage::read(&folder.join("claude-usage.json")).is_some());
}
