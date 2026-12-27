//! The menus of the dock and of the apps on it, and where they open.
use super::*;
use crate::scene_files as files;

const READY_SCENES: usize = 3;
/// Of the scenes that people made, in the menu. The scene maker shows more.
const MOST_OWN: usize = 8;

/// What is left to do once the dock is no longer borrowed, because it lets other messages in.
pub(super) struct Menu {
    pub(super) place: RECT,
    pub(super) edge: DockEdge,
    pub(super) owner: HWND,
    pub(super) entries: Vec<Entry<Action>>,
    pub(super) chosen_by_test: Option<Option<usize>>,
}

impl Dock {
    pub(super) fn front(&self) -> Window {
        self.test.as_ref().map_or_else(Window::foreground, |test| test.front)
    }

    pub(super) fn right_click(&mut self, x: i32, y: i32) -> Option<Menu> {
        let part = self.view.part_at(x as f32, y as f32);
        if let Some((i, part)) = part.and_then(|part| if let Part::App(i) = part { Some((i, part)) } else { None }) {
            let app = self.facts.apps.get(i)?;
            let entries = self.app_entries(app);
            return self.menu_at(part, entries);
        }
        if part == Some(Part::Start) {
            let mut entries = system_menu::entries();
            entries.extend([
                Entry::Line,
                Entry::More("USB devices".into(), status_area::device_entries()),
                Entry::More("Dockcraft".into(), self.dock_entries()),
            ]);
            return self.menu_at(Part::Start, entries);
        }
        let mouse = self.mouse();
        let place = RECT { left: mouse.0, top: mouse.1, right: mouse.0, bottom: mouse.1 };
        Some(self.menu(place, self.dock_entries()))
    }

    fn app_entries(&self, app: &DockItem) -> Vec<Entry<Action>> {
        let mut entries = window_entries(app);
        let is_open = !app.windows.is_empty();
        if is_open {
            entries.push(Entry::Line);
        }
        let files = recent::files_of(&app.key);
        if !files.is_empty() {
            entries.push(Entry::More(
                "Recent files".into(),
                files
                    .into_iter()
                    .map(|(name, path)| Entry::new(name, Action::OpenWith(app.key.clone(), path)))
                    .collect(),
            ));
        }
        entries.push(Entry::new(if is_open { "Open another" } else { "Open" }, Action::Open(app.key.clone())));
        let pinned = self.settings.pinned.iter().any(|key| key.to_lowercase() == app.key.to_lowercase());
        entries.push(Entry::new(
            if pinned { "Unpin from dock" } else { "Pin to dock" },
            Action::Pin(app.key.clone(), !pinned),
        ));
        if is_open {
            let windows: Vec<Window> = app.windows.iter().map(|open| open.window).collect();
            entries.push(Entry::new(
                if windows.len() > 1 { "Close all windows" } else { "Close window" },
                Action::Close(windows),
            ));
        }
        entries
    }

    fn dock_entries(&self) -> Vec<Entry<Action>> {
        let scene = |name, kind: SceneKind| Entry::checked(name, self.theme() == kind.into(), Action::Scene(kind));
        let mut entries = vec![
            scene("Snow", SceneKind::Snow),
            scene("Grass", SceneKind::Grass),
            scene("Cherry blossom", SceneKind::CherryBlossom),
            Entry::Line,
            Entry::checked(
                "Windows key opens this Start",
                self.settings.windows_key_opens_panel,
                Action::WindowsKeyOpensPanel,
            ),
            Entry::checked(
                "Alt+Tab opens the dock's switcher",
                self.settings.alt_tab_opens_switcher,
                Action::AltTabOpensSwitcher,
            ),
            Entry::new(
                if self.settings.hide_taskbar { "Show Windows taskbar" } else { "Hide Windows taskbar" },
                Action::HideTaskbar(!self.settings.hide_taskbar),
            ),
            Entry::More("Status bar".into(), self.bar_entries()),
            Entry::More(
                "Widgets".into(),
                widgets::choices()
                    .into_iter()
                    .map(|(kind, shown)| Entry::checked(kind.name(), shown, Action::Widget(kind)))
                    .collect(),
            ),
            Entry::new("Customize…", Action::Customize),
            Entry::new("Make a scene…", Action::MakeScene { is_new: true }),
            Entry::new("Close dock", Action::Quit),
        ];
        let in_use = self.settings.own_scene.as_ref().filter(|_| self.own_scene.is_some());
        let own = files::list(&self.scenes_folder())
            .into_iter()
            .map(|(id, design)| Entry::checked(&design.name, in_use == Some(&id), Action::OwnScene(id)));
        entries.splice(READY_SCENES..READY_SCENES, own.take(MOST_OWN).collect::<Vec<_>>());
        entries
    }

    pub(super) fn menu_at(&mut self, part: Part, entries: Vec<Entry<Action>>) -> Option<Menu> {
        let place = self.on_screen(part)?;
        Some(self.menu(place, entries))
    }

    pub(super) fn on_screen(&self, part: Part) -> Option<RECT> {
        let (at, dock) = (self.view.place_of(part)?, self.place());
        let (left, top) = (dock.left + at.x as i32, dock.top + at.y as i32);
        Some(RECT { left, top, right: left + at.width as i32, bottom: top + at.height as i32 })
    }

    pub(super) fn flyout_home(&self, flyout: Flyout) -> Option<Home> {
        self.bar_home().or_else(|| {
            let part = self.on_screen(if flyout == Flyout::Notifications { Part::Clock } else { Part::Status })?;
            Some(Home {
                edge: self.settings.edge,
                part,
                clear: self.place(),
                area: rect(self.area),
                scale: self.screen_scale,
            })
        })
    }

    pub(super) fn menu(&mut self, place: RECT, entries: Vec<Entry<Action>>) -> Menu {
        self.menu_open = true;
        self.tip.hide();
        self.tray_list.hide();
        Menu {
            place,
            edge: self.settings.edge,
            owner: self.input,
            entries,
            chosen_by_test: self.test.as_mut().map(|test| test.menu_choice.take()),
        }
    }
}

pub(super) fn window_entries(app: &DockItem) -> Vec<Entry<Action>> {
    let short = |title: &str| {
        if title.chars().count() > 60 {
            title.chars().take(60).chain(['…']).collect()
        } else {
            title.to_string()
        }
    };
    app.windows.iter().map(|open| Entry::new(short(&open.title), Action::Show(open.window))).collect()
}

/// Lets the person choose and does it. The dock must not be borrowed.
pub(super) fn open_menu(menu: Menu) -> Result<()> {
    let Menu { place, edge, owner, entries, chosen_by_test } = menu;
    let action = match chosen_by_test {
        None => menu::choose(owner, place, edge, entries),
        Some(chosen) => chosen.and_then(|i| menu::pick(entries, i)),
    };
    DOCK.with(|cell| {
        let mut cell = cell.borrow_mut();
        let Some(dock) = cell.as_mut() else { return Ok(()) };
        dock.menu_open = false;
        action.map_or(Ok(()), |action| dock.act(action))
    })
}
