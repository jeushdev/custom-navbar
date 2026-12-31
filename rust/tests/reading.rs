//! Reads the real dock the way a screen reader does, beyond the left side of all screens, so nothing shows and nothing of
//! the person is touched: cargo test --test reading -- --ignored
use dockcraft::testing::{installer_of, open_samples, Driver, Test};
use dockcraft::widget_state::Kind;
use std::process::{Child, Command};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::core::{implement, Interface, Result};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const AREA: [i32; 4] = [-6000, 100, -4080, 1140];
// In the dock's menu.
const CUSTOMIZE: isize = 28;
const MAKE: isize = 29;
const NOTHING_SAVED: &str = r#"{"Pinned":["Microsoft.Windows.Explorer"],"StartPinned":["Microsoft.Windows.Explorer"]}"#;

/// Doesn't stay behind when the test fails.
struct Ended(Child);

impl Drop for Ended {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

struct Reader(IUIAutomation);

impl Reader {
    fn new() -> Self {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
            Reader(CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).unwrap())
        }
    }

    /// Everything in a window by its name, in order. Windows gives an error now and then while the window changes.
    fn all(&self, window: HWND) -> Vec<(String, IUIAutomationElement)> {
        let start = Instant::now();
        loop {
            match self.try_all(window) {
                Ok(all) => return all,
                Err(problem) => assert!(start.elapsed() < Duration::from_secs(5), "it can't be read: {problem}"),
            }
            sleep(Duration::from_millis(50));
        }
    }

    fn try_all(&self, window: HWND) -> Result<Vec<(String, IUIAutomationElement)>> {
        unsafe {
            let root = self.0.ElementFromHandle(window)?;
            let all = root.FindAll(TreeScope_Children, &self.0.ControlViewCondition()?)?;
            (0..all.Length()?)
                .map(|i| {
                    let element = all.GetElement(i)?;
                    Ok((element.CurrentName()?.to_string(), element))
                })
                .collect()
        }
    }

    fn names(&self, window: HWND) -> Vec<String> {
        self.all(window).into_iter().map(|(name, _)| name).collect()
    }

    fn find(&self, window: HWND, name: &str) -> IUIAutomationElement {
        let all = self.all(window);
        let found = all.iter().find(|(known, _)| known.starts_with(name)).map(|(_, element)| element.clone());
        found.unwrap_or_else(|| panic!("{name} is not in {:?}", all.iter().map(|(name, _)| name).collect::<Vec<_>>()))
    }

    fn press(&self, window: HWND, name: &str) {
        let element = self.find(window, name);
        unsafe {
            pattern::<IUIAutomationInvokePattern>(&element, UIA_InvokePatternId).Invoke().unwrap();
        }
    }

    fn focused(&self, window: HWND) -> Option<String> {
        let all = self.all(window);
        all.into_iter()
            .find(|(_, one)| unsafe { one.CurrentHasKeyboardFocus() }.unwrap().as_bool())
            .map(|(name, _)| name)
    }
}

fn pattern<T: Interface>(element: &IUIAutomationElement, id: UIA_PATTERN_ID) -> T {
    unsafe { element.GetCurrentPattern(id) }.unwrap().cast().unwrap()
}

fn is_on(element: &IUIAutomationElement) -> bool {
    let toggle: IUIAutomationTogglePattern = pattern(element, UIA_TogglePatternId);
    unsafe { toggle.CurrentToggleState() }.unwrap() == ToggleState_On
}

/// Hears what the keyboard of one program is on.
#[implement(IUIAutomationFocusChangedEventHandler)]
struct Listener(i32, Mutex<Sender<String>>);

impl IUIAutomationFocusChangedEventHandler_Impl for Listener_Impl {
    fn HandleFocusChangedEvent(&self, sender: Option<&IUIAutomationElement>) -> Result<()> {
        if let Some(element) = sender {
            if unsafe { element.CurrentProcessId() }? == self.0 {
                let _ = self.1.lock().unwrap().send(unsafe { element.CurrentName() }?.to_string());
            }
        }
        Ok(())
    }
}

fn key(window: HWND, key: VIRTUAL_KEY) {
    unsafe { SendMessageW(window, WM_KEYDOWN, WPARAM(key.0 as usize), LPARAM(0)) };
}

fn until(what: &str, is_so: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed() < Duration::from_secs(8), "it never happened that {what}");
        sleep(Duration::from_millis(30));
    }
}

fn start(name: &str) -> Driver {
    Driver::start_with(env!("CARGO_BIN_EXE_dockcraft"), name, AREA, 0, 0, Some(NOTHING_SAVED))
}

#[test]
#[ignore = "starts a dock"]
fn reads_the_dock_and_the_start_panel() {
    let (dock, reader) = (start("read-dock"), Reader::new());
    let names = reader.names(dock.window);
    assert_eq!(names[..2], ["Start", "Search"], "{names:?}");
    assert!(names.iter().all(|name| !name.is_empty()));
    unsafe {
        // What it says about a button's place is where the button is.
        let (x, y) = dock.part(0);
        let place = reader.find(dock.window, "Start").CurrentBoundingRectangle().unwrap();
        assert!((place.left..place.right).contains(&x) && (place.top..place.bottom).contains(&y), "{place:?}");
        let there = reader.0.ElementFromPoint(POINT { x, y }).unwrap();
        assert_eq!(there.CurrentName().unwrap(), "Start");
        assert_eq!(there.CurrentControlType().unwrap(), UIA_ButtonControlTypeId);
    }

    let (tell, told) = channel();
    let listener: IUIAutomationFocusChangedEventHandler = Listener(dock.process.id() as i32, Mutex::new(tell)).into();
    unsafe { reader.0.AddFocusChangedEventHandler(None, &listener) }.unwrap();
    let hears = |name: &str| {
        while told.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| panic!("{name} is not said")) != name {}
    };
    reader.press(dock.window, "Start");
    let panel = dock.window("Dockcraft Start");
    until("the panel opens", || dock.panel().open);
    hears("Search");
    assert_eq!(reader.focused(panel).as_deref(), Some("Search"));
    let names = reader.names(panel);
    assert!(names.contains(&"Account of Example".into()) && names.contains(&"Power".into()), "{names:?}");

    dock.type_text("notes");
    until("the file is found", || reader.names(panel).iter().any(|name| name.starts_with("Notes.txt")));
    let field: IUIAutomationValuePattern = pattern(&reader.find(panel, "Search"), UIA_ValuePatternId);
    assert_eq!(unsafe { field.CurrentValue() }.unwrap(), "notes");
    let first = reader.names(panel)[1].clone();
    assert_eq!(reader.focused(panel), Some(first.clone()), "the chosen result is what Enter opens");
    hears(&first);
    reader.press(panel, "Notes.txt");
    until("it opens", || dock.log().contains("Notes.txt"));
    unsafe { reader.0.RemoveFocusChangedEventHandler(&listener) }.unwrap();
}

#[test]
#[ignore = "starts a dock"]
fn reads_and_changes_choices() {
    let (dock, reader) = (start("read-choices"), Reader::new());
    dock.ask(Test::SET_MENU_CHOICE, CUSTOMIZE);
    dock.click(dock.part(1), WM_RBUTTONDOWN, WM_RBUTTONUP);
    let window = dock.window("Dockcraft Customize");
    until("Customize opens", || dock.sees("Dockcraft Customize"));
    reader.press(window, "Keys and taskbar");
    let name = "Windows key";
    until("the page opens", || reader.names(window).iter().any(|known| known.starts_with(name)));
    let before = is_on(&reader.find(window, name));
    let toggle: IUIAutomationTogglePattern = pattern(&reader.find(window, name), UIA_TogglePatternId);
    unsafe { toggle.Toggle() }.unwrap();
    until("the switch turns", || is_on(&reader.find(window, name)) != before);
    reader.press(window, "Good to know");
    until("the tips are there to read", || {
        reader.names(window).iter().filter(|name| name.starts_with("Ctrl+Alt+B") || name.contains("slid away")).count()
            == 2
    });
    key(window, VK_TAB);
    assert_eq!(reader.focused(window), Some(reader.names(window)[0].clone()));
    reader.press(window, "Close");
    until("Customize closes", || !dock.sees("Dockcraft Customize"));

    // The status bar, and a slider in its panel.
    let bar = dock.window("Dockcraft status bar");
    let names = reader.names(bar);
    assert!(names.last().unwrap().ends_with("Notifications and calendar"), "{names:?}");
    reader.press(bar, &names[names.len() - 2]); // All but the time open it.
    until("the panel opens", || dock.sees("Dockcraft quick settings"));
    let panel = dock.window("Dockcraft quick settings");
    assert!(is_on(&reader.find(panel, "Wi-Fi")) && !is_on(&reader.find(panel, "Bluetooth")));
    let links = ["Wi-Fi networks", "USB", "Sound output", "Cast", "Battery saver", "Night light", "Do not disturb"];
    let told = reader.names(panel);
    assert!(links.iter().all(|link| told.contains(&link.to_string())), "pictures have names too: {told:?}");
    if names.iter().any(|name| name.starts_with("Volume")) {
        let volume: IUIAutomationRangeValuePattern = pattern(&reader.find(panel, "Volume"), UIA_RangeValuePatternId);
        let goal = if unsafe { volume.CurrentValue() }.unwrap() == 30.0 { 40.0 } else { 30.0 };
        unsafe { volume.SetValue(goal) }.unwrap();
        until("the volume is asked for", || dock.log().contains(&format!("Volume({})", goal / 100.0)));
    }
}

#[test]
#[ignore = "starts a dock"]
fn reads_the_widgets_the_maker_and_alt_tab() {
    let (dock, reader) = (start("read-widgets"), Reader::new());
    let focus = dock.widget(Kind::Focus).unwrap().handle();
    let names = reader.names(focus);
    let buttons = ["5 minutes more", "Change the minutes", "More for Focus timer", "Hide Focus timer"];
    assert!(buttons.iter().all(|button| names.contains(&button.to_string())), "{names:?}");
    reader.press(focus, "Start");
    until("the timer runs", || reader.names(focus).contains(&"Pause".into()));
    let music = dock.widget(Kind::Music).unwrap().handle();
    assert!(["Previous", "Next"].iter().all(|name| reader.names(music).contains(&name.to_string())));

    dock.ask(Test::SET_MENU_CHOICE, MAKE);
    dock.click(dock.part(1), WM_RBUTTONDOWN, WM_RBUTTONUP);
    let maker = dock.window("Dockcraft Scene Maker");
    until("the maker opens", || dock.sees("Dockcraft Scene Maker"));
    for page in ["Start", "Ask AI", "Colors", "Land and air", "Draw", "Share"] {
        reader.press(maker, page);
        until("the page opens", || {
            let choice: IUIAutomationSelectionItemPattern =
                pattern(&reader.find(maker, page), UIA_SelectionItemPatternId);
            unsafe { choice.CurrentIsSelected() }.unwrap().as_bool()
        });
        for (name, element) in reader.all(maker) {
            let place = unsafe { element.CurrentBoundingRectangle() }.unwrap();
            assert!(!name.is_empty() && place.right > place.left, "{page}: {name:?} {place:?}");
        }
    }
    reader.press(maker, "Draw");
    until("the drawing shows", || reader.names(maker).iter().any(|name| name.contains("column 1, row 1")));
    reader.press(maker, "Close");
    until("the maker closes", || !dock.sees("Dockcraft Scene Maker"));

    open_samples(3, (AREA[0], AREA[1], 400, 300));
    dock.ask(Test::SWITCH_STEP, 1);
    until("Alt+Tab shows", || dock.switcher().0);
    let switcher = dock.window("Dockcraft switcher");
    let names = reader.names(switcher);
    assert!(names.len() == 3 && names.iter().all(|name| name.starts_with("Dockcraft sample")), "{names:?}");
    assert_eq!(reader.focused(switcher).as_ref(), names.get(dock.switcher().2));
    dock.ask(Test::SWITCH_FINISH, 0);
}

#[test]
#[ignore = "opens the installer"]
fn reads_the_installer() {
    let folder = Driver::new_folder("read-installer");
    let mut installer = Ended(
        Command::new(env!("CARGO_BIN_EXE_dockcraft"))
            .arg("--uninstall")
            .arg("--places")
            .arg(&folder)
            .args(["--area", &AREA.map(|side| side.to_string()).join(",")])
            .spawn()
            .unwrap(),
    );
    let (window, reader) = (installer_of(installer.0.id()), Reader::new());
    let names = reader.names(window);
    assert_eq!(names[..3], ["Also delete my settings and notes", "Cancel", "Remove"]);
    assert!(names[3].starts_with("Remove Dockcraft?"));
    reader.press(window, "Cancel");
    until("it closes", || !unsafe { IsWindow(window) }.as_bool());
    let _ = installer.0.wait();
    let _ = std::fs::remove_dir_all(folder);
}
