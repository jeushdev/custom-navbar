//! Does everything many times over and checks that the dock doesn't keep growing. It takes a few minutes, so check.ps1
//! leaves it out: cargo test --test endurance -- --ignored --nocapture
use dockcraft::testing::{open_samples, Driver, Test};
use dockcraft::widget_state::Kind;
use std::thread::sleep;
use std::time::Duration;
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const APP: u32 = Test::APP_IN_FRONT | Test::COVERED;

/// Private memory in KB, handles, and objects for drawing and for windows.
#[derive(Clone, Copy, Debug)]
struct Use([i64; 4]);

fn used(dock: &Driver) -> Use {
    #[repr(C)]
    #[derive(Default)]
    struct Memory {
        size: u32,
        faults: u32,
        sizes: [usize; 9],
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn K32GetProcessMemoryInfo(process: HANDLE, memory: *mut Memory, size: u32) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetGuiResources(process: HANDLE, kind: u32) -> u32;
    }
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, dock.process.id()).unwrap();
        let mut memory = Memory { size: size_of::<Memory>() as u32, ..Default::default() };
        assert!(K32GetProcessMemoryInfo(process, &mut memory, memory.size) != 0);
        let mut handles = 0;
        GetProcessHandleCount(process, &mut handles).unwrap();
        let (drawing, windows) = (GetGuiResources(process, 0), GetGuiResources(process, 1));
        let _ = CloseHandle(process);
        Use([memory.sizes[8] as i64 / 1024, handles as i64, drawing as i64, windows as i64])
    }
}

fn choose(dock: &Driver, entry: usize) {
    let (x, y) = dock.part(1);
    dock.ask(Test::SET_MENU_CHOICE, entry as isize);
    dock.send(WM_RBUTTONUP, x, y);
}

fn still(dock: &mut Driver) {
    dock.until("it stands still", |dock| !dock.state().moving);
}

type Step = (&'static str, fn(&mut Driver, usize));

const STEPS: [Step; 6] = [
    ("start panel", |dock, _| {
        dock.click(dock.part(0), WM_LBUTTONDOWN, WM_LBUTTONUP);
        dock.until("it opens", |dock| dock.panel().open && !dock.panel().moving);
        dock.type_text("note");
        sleep(Duration::from_millis(200));
        dock.click(dock.part(0), WM_LBUTTONDOWN, WM_LBUTTONUP);
        dock.until("it closes", |dock| !dock.panel().open && !dock.panel().moving);
    }),
    ("switcher", |dock, _| {
        dock.ask(Test::SWITCH_STEP, 1);
        dock.until("it shows", |dock| dock.switcher().0 && !dock.switcher().1);
        dock.ask(Test::SWITCH_FINISH, 0);
    }),
    ("hiding", |dock, _| {
        dock.mouse(dock.area[0] + 300, dock.area[1] + 300); // Under the mouse, it stays.
        dock.situation(APP);
        dock.until("it hides", |dock| dock.state().away);
        dock.situation(0);
        dock.until("it is back", |dock| !dock.state().away && !dock.state().moving);
    }),
    ("scenes and looks", |dock, i| {
        choose(dock, (i + 1) % 3);
        choose(dock, 28);
        dock.customize(9 + 7 + i % 3);
        still(dock);
        dock.customize(8);
    }),
    ("widgets", |dock, _| {
        for _ in 0..2 {
            (0..Kind::ALL.len()).for_each(|kind| choose(dock, 17 + kind));
        }
        assert!(dock.log().contains("Widget(Music)"));
    }),
    ("tray icons", |dock, i| {
        let image = unsafe { LoadIconW(None, if i % 2 == 0 { IDI_APPLICATION } else { IDI_WARNING }) }.unwrap();
        for _ in 0..50 {
            dock.send_tray_icon(|icon| {
                (icon.window, icon.id, icon.flags, icon.icon) = (dock.window.0 as u32, 1, 2 | 4, image.0 as u32);
            });
        }
        unsafe { SendMessageW(dock.window, RegisterWindowMessageW(w!("TaskbarCreated")), None, None) };
    }),
];

#[test]
#[ignore = "takes minutes"]
fn does_not_grow_with_use() {
    let rounds: usize = std::env::var("ROUNDS").ok().and_then(|text| text.parse().ok()).unwrap_or(60);
    let mut dock = Driver::start(env!("CARGO_BIN_EXE_dockcraft"), "endurance", [-6000, 100, -4080, 1140], 0, 0);
    open_samples(4, (-5900, 200, 500, 320));
    let mut problems = vec![];
    let only = std::env::var("STEP").unwrap_or_default(); // A part of its name, to look into one.
    for (name, step) in STEPS.into_iter().filter(|(name, _)| name.contains(&only)) {
        // Much is only made at the first use, and Windows keeps some memory for later.
        (0..rounds).for_each(|i| step(&mut dock, i));
        sleep(Duration::from_secs(3));
        let before = used(&dock);
        (0..rounds).for_each(|i| step(&mut dock, i));
        sleep(Duration::from_secs(3));
        let after = used(&dock);
        let grown: Vec<i64> = (0..4).map(|i| after.0[i] - before.0[i]).collect();
        println!("{name}: {before:?} grew by {grown:?} in {rounds} rounds");
        // Memory goes up and down by a few MB, so a small leak needs more ROUNDS to show.
        if grown[0] > 50 * rounds as i64 || grown[1..].iter().any(|count| *count >= rounds as i64 / 2) {
            problems.push(name);
        }
    }
    assert!(problems.is_empty(), "these leak: {problems:?}");
}
