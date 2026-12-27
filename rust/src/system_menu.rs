//! What a right click on Start offers, as in the Windows taskbar.
use crate::dock::Action;
use crate::menu::Entry;
use crate::power::Power;
use crate::search::Target;

const TERMINAL: &str = "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App";

pub fn entries() -> Vec<Entry<Action>> {
    let page = |name: &str, page: &str| Entry::new(name, Action::Run(Target::Page(page.into())));
    let tool = |name: &str, what: &str| Entry::new(name, Action::Run(Target::File(what.into())));
    let power = |name: &str, power| Entry::new(name, Action::Power(power));
    vec![
        page("Installed apps", "appsfeatures"),
        page("Power options", "powersleep"),
        page("System", "about"),
        page("Network connections", "network"),
        tool("Event Viewer", "eventvwr.msc"),
        tool("Device Manager", "devmgmt.msc"),
        tool("Disk Management", "diskmgmt.msc"),
        tool("Computer Management", "compmgmt.msc"),
        Entry::new("Terminal", Action::Open(TERMINAL.into())),
        Entry::new("Terminal as administrator", Action::RunAsAdministrator(TERMINAL.into())),
        Entry::Line,
        tool("Task Manager", "taskmgr.exe"),
        page("Settings", ""),
        tool("File Explorer", "explorer.exe"),
        Entry::new("Search", Action::Start),
        tool("Run", "shell:::{2559a1f3-21d7-11d4-bdaf-00c04f60b9f0}"),
        Entry::Line,
        Entry::More(
            "Shut down or sign out".into(),
            vec![
                power("Lock", Power::Lock),
                power("Sign out", Power::SignOut),
                power("Sleep", Power::Sleep),
                power("Shut down", Power::ShutDown),
                power("Restart", Power::Restart),
            ],
        ),
        tool("Show desktop", "shell:::{3080f90d-d7ad-11d9-bd98-0000947b0257}"),
    ]
}
