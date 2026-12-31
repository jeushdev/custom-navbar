//! The Customize window, where people make the dock their own. It only shows pages and tells what was clicked: the pages
//! are made anew from the settings after each choice, and every choice counts at once. To add settings, add a page or a
//! row in `pages`, or push your own page to its result, with an `Action` of the dock for each option.
//! The first time someone starts the dock, the window shows the pages of `setup_pages` instead, one after the other.
use crate::design::Design;
use crate::dock::{Action, BarChange};
use crate::graphics::{paint, Font, Graphics, Pen, Place, Text, LIGHT};
use crate::layout::is_upright;
use crate::look::*;
use crate::newcomer::FoundApp;
use crate::readable::{on_screen, Role, Thing};
use crate::scene::{DockEdge, Scene, SceneKind};
use crate::scene_files::Kept;
use crate::settings::{BarSpot, Settings};
use crate::widgets;
use std::borrow::Cow;
use std::sync::Arc;
use windows::core::{w, Interface, Result, PCWSTR};
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{ContainerVisual, SpriteVisual};

pub const CLASS: PCWSTR = w!("Dockcraft Customize");

const WIDTH: f32 = 660.0;
const HEIGHT: f32 = 500.0;
const SIDE: f32 = 176.0; // The list of pages.
const LEFT: f32 = SIDE + 24.0;
const ROOM: f32 = WIDTH - LEFT - 24.0;
const HEADER: f32 = 58.0;
const GAP: f32 = 8.0;
const ANSWER: f32 = 76.0; // The height of one.
const CLOSE: Place = Place { x: WIDTH - 46.0, y: 14.0, width: 32.0, height: 32.0 };

const FAINT_TEXT: u32 = 0xB4F2F2F5;
const DARK: u32 = 0xFF1B1C1E; // On the highlight color.
const CARD: u32 = 0x1AFFFFFF;
const CARD_HOVERED: u32 = 0x2EFFFFFF;
const CARD_EDGE: u32 = 0x26FFFFFF;
const SHADE: u32 = 0x26000000;
const FOCUS: u32 = 0xFFFFFFFF;

pub struct Page {
    pub name: &'static str,
    pub symbol: &'static str,
    /// None for a page that only sets things.
    pub question: Option<Question>,
    pub rows: Vec<Row>,
}

/// What a page asks, at its top instead of its name.
pub struct Question {
    pub title: &'static str,
    /// What going on to another page without an answer does. None once it is answered.
    pub if_skipped: Option<Action>,
}

pub enum Row {
    /// One of these.
    Choice { name: &'static str, options: Vec<Choice> },
    /// On or off. The action is for a click.
    Switch { name: Cow<'static, str>, about: &'static str, is_on: bool, action: Action },
    /// One answer to the page's question: whether the dock replaces the taskbar.
    Answer { name: &'static str, about: &'static str, replaces: bool, is_chosen: bool },
    /// Only to read.
    Tip { symbol: &'static str, title: &'static str, text: Cow<'static, str> },
}

pub struct Choice {
    pub name: Cow<'static, str>,
    pub face: Face,
    pub is_chosen: bool,
    pub action: Action,
}

/// How an option looks.
#[derive(Clone)]
pub enum Face {
    /// Only its name.
    Words,
    /// A round spot in 0xAARRGGBB. The chosen one's name shows beside the row's name.
    Spot(u32),
    /// A small screen with the dock at this place.
    Screen(DockEdge, Along),
    Corners(Corners),
    /// None for no scenery.
    Scenery(Option<SceneKind>),
    /// A scene that somebody made.
    Own(Arc<Design>),
    Symbol(&'static str),
}

fn choice(name: &'static str, face: Face, is_chosen: bool, change: Change) -> Choice {
    Choice { name: name.into(), face, is_chosen, action: Action::Change(change) }
}

/// What only an installed dock can do. None if it can't.
#[derive(Clone, Copy, Default)]
pub struct Extras {
    pub starts_with_windows: Option<bool>,
    pub reads_claude: Option<bool>,
}

/// The scenes that people made, and which one the dock wears.
#[derive(Clone, Copy, Default)]
pub struct OwnScenes<'a> {
    pub all: &'a [Kept],
    pub in_use: Option<&'a str>,
}

/// The most of them that fit on the page. The scene maker shows more.
const MOST_OWN: usize = 4;

/// The person's own scenes, and the way to make one.
fn own_row(own: OwnScenes) -> Row {
    let is_chosen = |id: &str| own.in_use == Some(id);
    let mut all: Vec<&Kept> = own.all.iter().collect();
    all.sort_by_key(|(id, _)| !is_chosen(id)); // The one in use is never missing.
    let mut options: Vec<Choice> = all
        .into_iter()
        .take(MOST_OWN)
        .map(|(id, design)| Choice {
            name: design.name.clone().into(),
            face: Face::Own(Arc::new(design.clone())),
            is_chosen: is_chosen(id),
            action: Action::OwnScene(id.clone()),
        })
        .collect();
    let make = |name: &'static str, symbol, is_new| Choice {
        name: name.into(),
        face: Face::Symbol(symbol),
        is_chosen: false,
        action: Action::MakeScene { is_new },
    };
    if own.in_use.is_some() {
        options.push(make("Change this one", "\u{E70F}", false));
    }
    options.push(make("Make a scene", "\u{E710}", true));
    Row::Choice { name: "Your scenes", options }
}

pub fn pages(settings: &Settings, extras: Extras, own: OwnScenes) -> Vec<Page> {
    let (look, edge) = (&settings.look, settings.edge);
    let sides =
        [("Bottom", DockEdge::Bottom), ("Top", DockEdge::Top), ("Left", DockEdge::Left), ("Right", DockEdge::Right)];
    let scenes = [
        ("Snow", Some(SceneKind::Snow)),
        ("Grass", Some(SceneKind::Grass)),
        ("Cherry blossom", Some(SceneKind::CherryBlossom)),
        ("None", None),
    ];
    let is_ready = look.no_scenery || own.in_use.is_none();
    let scene = if look.no_scenery { None } else { Some(settings.scene) };
    let own = OwnScenes { in_use: own.in_use.filter(|_| !look.no_scenery), ..own };
    let show = |name: &'static str, about, piece| Row::Switch {
        name: name.into(),
        about,
        is_on: look.shows(piece),
        action: Action::Change(Change::Show(piece, !look.shows(piece))),
    };
    let sizes = Size::ALL.map(|size| (size.name(), size));
    let corners = Corners::ALL.map(|corners| (["Round", "Soft", "Square"][corners as usize], corners));
    let tints = Tint::ALL.map(|tint| (["Charcoal", "Night", "Forest", "Plum", "Cocoa", "Black"][tint as usize], tint));
    let glasses = Glass::ALL.map(|glass| (["Clear", "Frosted", "Solid"][glass as usize], glass));
    let accents = Accent::ALL.map(|accent| (["Grass", "Sky", "Blossom", "Sun", "Fox"][accent as usize], accent));
    let bar = |name: &'static str, is_chosen, change| Choice {
        name: name.into(),
        face: Face::Words,
        is_chosen,
        action: Action::StatusBar(change),
    };
    let spots =
        [("Bottom right", BarSpot::BottomRight), ("Top right", BarSpot::TopRight), ("Top middle", BarSpot::TopMiddle)];
    let mut pieces = vec![
        show("Search", "Start opens the same search", Piece::Search),
        show("Music", "What plays now, with its buttons", Piece::Music),
        show("Background apps", "The icons of apps that run unseen", Piece::Tray),
    ];
    if !settings.show_status_bar {
        // Else that shows these.
        pieces.insert(2, show("Claude usage", "How much of the 5-hour limit is used", Piece::Usage));
        pieces.push(show("Network and battery", "Opens the quick settings", Piece::Status));
        pieces.push(show("Clock", "Opens notifications and the calendar", Piece::Clock));
    }
    let start = extras.starts_with_windows.map(|is_on| Row::Switch {
        name: "Start with Windows".into(),
        about: "Opens the dock when you sign in",
        is_on,
        action: Action::StartWithWindows(!is_on),
    });
    let claude = extras.reads_claude.map(|is_on| Row::Switch {
        name: "Read the usage of Claude Code".into(),
        about: "Adds the dock to its status line. What you have there stays",
        is_on,
        action: Action::ReadClaude(!is_on),
    });
    let mut all = vec![
        Page {
            name: "Place and size",
            symbol: "\u{E7F4}",
            question: None,
            rows: vec![
                Row::Choice {
                    name: "Side of the screen",
                    options: sides
                        .map(|(name, side)| {
                            choice(name, Face::Screen(side, look.along), side == edge, Change::Edge(side))
                        })
                        .into(),
                },
                Row::Choice {
                    name: "Where along it",
                    options: Along::ALL
                        .map(|along| choice(along.name(edge), Face::Words, along == look.along, Change::Along(along)))
                        .into(),
                },
                Row::Choice {
                    name: "Size",
                    options: sizes
                        .map(|(name, size)| choice(name, Face::Words, size == look.size, Change::Size(size)))
                        .into(),
                },
                Row::Choice {
                    name: "Corners",
                    options: corners
                        .map(|(name, corners)| {
                            choice(name, Face::Corners(corners), corners == look.corners, Change::Corners(corners))
                        })
                        .into(),
                },
            ],
        },
        Page {
            name: "Colors",
            symbol: "\u{E790}",
            question: None,
            rows: vec![
                Row::Choice {
                    name: "Glass color",
                    options: tints
                        .map(|(name, tint)| {
                            choice(name, Face::Spot(0xFF000000 | tint.rgb()), tint == look.tint, Change::Tint(tint))
                        })
                        .into(),
                },
                Row::Choice {
                    name: "Glass",
                    options: glasses
                        .map(|(name, glass)| choice(name, Face::Words, glass == look.glass, Change::Glass(glass)))
                        .into(),
                },
                Row::Choice {
                    name: "Highlights",
                    options: accents
                        .map(|(name, accent)| {
                            choice(name, Face::Spot(accent.argb()), accent == look.accent, Change::Accent(accent))
                        })
                        .into(),
                },
            ],
        },
        Page {
            name: "Scenery",
            symbol: "\u{E8BA}",
            question: None,
            rows: vec![
                Row::Choice {
                    name: "Around the dock",
                    options: scenes
                        .map(|(name, kind)| {
                            let is_chosen = is_ready && kind == scene;
                            choice(name, Face::Scenery(kind), is_chosen, Change::Scenery(kind))
                        })
                        .into(),
                },
                own_row(own),
            ],
        },
        Page { name: "What to show", symbol: "\u{E7B3}", question: None, rows: pieces },
        Page {
            name: "Keys and taskbar",
            symbol: "\u{E765}",
            question: None,
            rows: vec![
                Row::Switch {
                    name: "Windows key opens this Start".into(),
                    about: "Else it opens the one of Windows",
                    is_on: settings.windows_key_opens_panel,
                    action: Action::WindowsKeyOpensPanel,
                },
                Row::Switch {
                    name: "Alt+Tab opens the dock's switcher".into(),
                    about: "With the scenery you chose",
                    is_on: settings.alt_tab_opens_switcher,
                    action: Action::AltTabOpensSwitcher,
                },
                Row::Switch {
                    name: "Hide the Windows taskbar".into(),
                    about: "Ctrl+Alt+B always brings it back",
                    is_on: settings.hide_taskbar,
                    action: Action::HideTaskbar(!settings.hide_taskbar),
                },
            ],
        },
        Page {
            name: "Status bar",
            symbol: "\u{E823}",
            question: None,
            rows: vec![
                Row::Switch {
                    name: "Show the status bar".into(),
                    about: "Always there, with the readings and the time of the dock",
                    is_on: settings.show_status_bar,
                    action: Action::StatusBar(BarChange::Show(!settings.show_status_bar)),
                },
                Row::Choice {
                    name: "Size of the status bar",
                    options: vec![
                        bar("Small", !settings.big_status_bar, BarChange::Big(false)),
                        bar("Big", settings.big_status_bar, BarChange::Big(true)),
                    ],
                },
                Row::Choice {
                    name: "Place of the status bar",
                    options: spots
                        .map(|(name, spot)| bar(name, settings.status_bar_spot == spot, BarChange::Spot(spot)))
                        .into(),
                },
            ],
        },
        Page {
            name: "Widgets",
            symbol: "\u{E8A9}",
            question: None,
            rows: vec![
                Row::Choice {
                    name: "On the desktop. Drag one anywhere, right-click it for more",
                    options: widgets::choices()
                        .into_iter()
                        .map(|(kind, is_chosen)| Choice {
                            name: kind.name().into(),
                            face: Face::Words,
                            is_chosen,
                            action: Action::Widget(kind),
                        })
                        .collect(),
                },
                Row::Choice {
                    name: "Size of the widgets",
                    options: Size::ALL[1..]
                        .iter()
                        .map(|&size| Choice {
                            name: size.name().into(),
                            face: Face::Words,
                            is_chosen: size == widgets::size(),
                            action: Action::WidgetSize(size),
                        })
                        .collect(),
                },
                Row::Switch {
                    name: "Widgets may move".into(),
                    about: "They keep still behind apps in any case",
                    is_on: widgets::may_move(),
                    action: Action::MoveWidgets,
                },
            ],
        },
    ];
    for (name, row) in [("Keys and taskbar", start), ("Status bar", claude)] {
        if let Some(page) = all.iter_mut().find(|page| page.name == name) {
            page.rows.extend(row);
        }
    }
    all.push(good_to_know(edge));
    all
}

/// How to find everything again. It is also the last page of the setup.
fn good_to_know(edge: DockEdge) -> Page {
    let side = match edge {
        DockEdge::Bottom => "bottom",
        DockEdge::Top => "top",
        DockEdge::Left => "left",
        DockEdge::Right => "right",
    };
    let tip = |symbol, title, text: &'static str| Row::Tip { symbol, title, text: text.into() };
    Page {
        name: "Good to know",
        symbol: "\u{E946}",
        question: None,
        rows: vec![
            Row::Tip {
                symbol: "\u{E7C9}",
                title: "The dock slid away?",
                text: format!("Move the mouse to the {side} edge of the screen, and it comes back").into(),
            },
            tip("\u{E712}", "Right-click for more", "The dock, its icons, the status bar and every widget have a menu"),
            tip(
                "\u{E765}",
                "Ctrl+Alt+B",
                "If the Windows taskbar is hidden, this closes the dock\nand brings the taskbar back",
            ),
            tip("\u{E8A7}", "Closed the dock?", "Open Dockcraft from the Start menu, like any other app"),
        ],
    }
}

/// The first thing that someone new is asked. Until they answer, "yes" shows as chosen.
fn taskbar_page(settings: &Settings, extras: Extras, is_answered: bool) -> Page {
    let replaces = !is_answered || settings.hide_taskbar;
    let answer = |name, about, yes| Row::Answer { name, about, replaces: yes, is_chosen: yes == replaces };
    let yes = if extras.starts_with_windows.is_some() {
        "Hides the Windows taskbar and opens Dockcraft when you sign in\nCtrl+Alt+B brings the taskbar back"
    } else {
        "Hides the Windows taskbar. Ctrl+Alt+B brings it back"
    };
    Page {
        name: "Taskbar",
        symbol: "\u{E90E}",
        question: Some(Question {
            title: "Use Dockcraft instead of the Windows taskbar?",
            if_skipped: (!is_answered).then_some(Action::ReplaceTaskbar(true)),
        }),
        rows: vec![
            answer("Yes, use Dockcraft", yes, true),
            answer("No, keep both", "Windows stays as it is, and Dockcraft sits above its taskbar", false),
        ],
    }
}

/// The pages for someone new, with the apps that were found.
pub fn setup_pages(settings: &Settings, extras: Extras, found: &[FoundApp], is_answered: bool) -> Vec<Page> {
    let rows = found
        .iter()
        .map(|app| {
            let is_on = settings.pinned.iter().any(|key| key.to_lowercase() == app.key.to_lowercase());
            Row::Switch {
                name: app.name.clone().into(),
                about: app.about,
                is_on,
                action: Action::Pin(app.key.clone(), !is_on),
            }
        })
        .collect();
    let apps = Page { name: "Your apps", symbol: "\u{E71D}", question: None, rows };
    let mut all = vec![taskbar_page(settings, extras, is_answered), apps];
    // The setup stays short.
    all.extend(pages(settings, extras, OwnScenes::default()).into_iter().filter(|page| page.name != "Colors"));
    for page in all.iter_mut().filter(|page| page.name == "Scenery") {
        page.rows.truncate(1);
    }
    all
}

/// What can be clicked, or reached with the keyboard.
#[derive(Clone, Debug, PartialEq)]
enum What {
    Page(usize),
    Next,
    Original,
    Close,
    Do(Action),
}

struct Spot {
    place: Place,
    what: What,
}

/// What the window wants the dock to do.
pub enum Wish {
    Act(Action),
    Close,
}

/// A glass window of the dock in the middle of the screen, such as this one.
pub struct Dialog {
    pub window: HWND,
    root: ContainerVisual,
    pub content: SpriteVisual,
    _target: DesktopWindowTarget,
}

pub fn dialog(graphics: &Graphics, owner: HWND, procedure: WNDPROC, class: PCWSTR, title: PCWSTR) -> Result<Dialog> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: procedure,
            hInstance: module.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        // It stays on top, so that it doesn't get lost while the dock is tried out.
        let window = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class,
            title,
            WS_POPUP,
            0,
            0,
            0,
            0,
            owner,
            None,
            module,
            None,
        )?;
        let yes = BOOL(1);
        DwmSetWindowAttribute(window, DWMWA_USE_HOSTBACKDROPBRUSH, &yes as *const _ as _, 4)?;
        let compositor = &graphics.compositor;
        let target = compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(window, false)?;
        let (root, content) = (compositor.CreateContainerVisual()?, compositor.CreateSpriteVisual()?);
        target.SetRoot(&root)?;
        Ok(Dialog { window, root, content, _target: target })
    }
}

impl Dialog {
    pub fn show(&self, area: RECT, (width, height): (f32, f32)) -> Result<()> {
        let (width, height) = (width.round() as i32, height.round() as i32);
        let (left, top) = ((area.left + area.right - width) / 2, (area.top + area.bottom - height) / 2);
        let how = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        unsafe { SetWindowPos(self.window, HWND_TOPMOST, left, top.max(area.top), width, height, how) }
    }

    pub fn hide(&self) -> Result<()> {
        let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
        self.root.Children()?.RemoveAll()?; // Frees its pictures.
        self.content.SetBrush(None)
    }

    pub fn put_glass(&self, graphics: &Graphics, size: Vector2, scale: f32) -> Result<()> {
        self.root.SetSize(size)?;
        let parts = self.root.Children()?;
        parts.RemoveAll()?;
        parts.InsertAtTop(&graphics.glass(size.X, size.Y, scale)?)?;
        self.content.SetSize(size)?;
        parts.InsertAtTop(&self.content)
    }
}

pub struct Customize {
    dialog: Dialog,
    pub is_open: bool,
    /// Whether it shows the pages for someone new.
    pub is_setup: bool,
    graphics: Graphics,
    scale: f32,
    pages: Vec<Page>,
    page: usize,
    spots: Vec<Spot>, // The pages, then the original look or the next page, then closing, then the options.
    hovered: Option<usize>,
    focused: Option<usize>,
}

impl Customize {
    pub fn new(graphics: &Graphics, owner: HWND, procedure: WNDPROC) -> Result<Self> {
        Ok(Customize {
            dialog: dialog(graphics, owner, procedure, CLASS, w!("Customize Dockcraft"))?,
            is_open: false,
            is_setup: false,
            graphics: graphics.clone(),
            scale: 1.0,
            pages: vec![],
            page: 0,
            spots: vec![],
            hovered: None,
            focused: None,
        })
    }

    pub fn window(&self) -> HWND {
        self.dialog.window
    }

    /// Shows it in the middle of this part of the screen, smaller if there is not enough room.
    pub fn open(&mut self, pages: Vec<Page>, is_setup: bool, area: RECT, scale: f32) -> Result<()> {
        let (wide, high) = ((area.right - area.left) as f32, (area.bottom - area.top) as f32);
        self.scale = scale.min(wide / WIDTH).min(high / HEIGHT);
        if is_setup != std::mem::replace(&mut self.is_setup, is_setup) {
            self.page = 0;
        }
        (self.hovered, self.focused) = (None, None);
        self.refresh(pages)?;
        self.dialog.show(area, (WIDTH * self.scale, HEIGHT * self.scale))?;
        self.is_open = true;
        // Glass that is made before the window shows stays dull.
        self.refresh_glass()
    }

    pub fn close(&mut self) -> Result<()> {
        if std::mem::take(&mut self.is_open) {
            self.dialog.hide()?;
        }
        Ok(())
    }

    /// Shows the settings as they are now.
    pub fn refresh(&mut self, pages: Vec<Page>) -> Result<()> {
        self.pages = pages;
        self.place_spots();
        self.draw()
    }

    /// Also for a new glass color or other corners.
    pub fn refresh_glass(&mut self) -> Result<()> {
        let size = Vector2 { X: (WIDTH * self.scale).round(), Y: (HEIGHT * self.scale).round() };
        self.dialog.put_glass(&self.graphics, size, self.scale)?;
        self.draw()
    }

    /// The middle of an option on the open page, or of the pages and buttons before them, in pixels from the corner.
    pub fn spot(&self, i: usize) -> Option<(i32, i32)> {
        let place = self.spots.get(i)?.place.scaled(self.scale);
        Some(((place.x + place.width / 2.0) as i32, (place.y + place.height / 2.0) as i32))
    }

    // Input.

    fn spot_at(&self, x: i32, y: i32) -> Option<usize> {
        self.spots.iter().position(|spot| spot.place.contains(x as f32 / self.scale, y as f32 / self.scale))
    }

    pub fn hover(&mut self, at: Option<(i32, i32)>) -> Result<()> {
        let over = at.and_then(|(x, y)| self.spot_at(x, y));
        if over == self.hovered {
            return Ok(());
        }
        self.hovered = over;
        self.draw()
    }

    pub fn press(&mut self, x: i32, y: i32) -> Result<Option<Wish>> {
        self.focused = None;
        let Some(i) = self.spot_at(x, y) else {
            // Anywhere else, the window can be dragged. Posted, because Windows handles all of the drag in one go.
            let _ =
                unsafe { PostMessageW(self.dialog.window, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0)) };
            return Ok(None);
        };
        self.choose(i)
    }

    /// Acts like a click on one of the spots.
    pub fn choose(&mut self, i: usize) -> Result<Option<Wish>> {
        let Some(what) = self.spots.get(i).map(|spot| spot.what.clone()) else { return Ok(None) };
        Ok(Some(match what {
            What::Page(page) => return self.turn_to(page),
            What::Next if self.page + 1 < self.pages.len() => return self.turn_to(self.page + 1),
            What::Next => Wish::Close,
            What::Original => Wish::Act(Action::Change(Change::Original)),
            What::Close => Wish::Close,
            What::Do(action) => Wish::Act(action),
        }))
    }

    /// For screen readers: all spots, with the options called after their row.
    pub fn things(&self) -> Vec<Thing> {
        let options = self.rows().into_iter().flat_map(|(row, _)| match row {
            Row::Choice { name, options } => options
                .iter()
                .map(|option| {
                    // Several widgets can show at once.
                    let role = match option.action {
                        Action::Widget(_) => Role::Switch(option.is_chosen),
                        Action::MakeScene { .. } => Role::Button,
                        _ => Role::Choice(option.is_chosen),
                    };
                    (format!("{name}: {}", option.name), role)
                })
                .collect(),
            Row::Switch { name, about, is_on, .. } => vec![(format!("{name}, {about}"), Role::Switch(*is_on))],
            Row::Answer { name, about, is_chosen, .. } => {
                vec![(format!("{name}, {about}"), Role::Choice(*is_chosen))]
            }
            Row::Tip { .. } => vec![],
        });
        let is_last = self.page + 1 >= self.pages.len();
        let buttons = self.spots.iter().map_while(|spot| {
            Some(match spot.what {
                What::Page(i) => (self.pages[i].name.to_string(), Role::Choice(i == self.page)),
                What::Next => (if is_last { "Done" } else { "Next" }.into(), Role::Button),
                What::Original => ("Original look".into(), Role::Button),
                What::Close => ("Close".into(), Role::Button),
                What::Do(_) => return None,
            })
        });
        let tips = self.rows().into_iter().enumerate().filter_map(|(i, (row, y))| {
            let Row::Tip { title, text, .. } = row else { return None };
            let place = on_screen(self.dialog.window, answer_place(y).scaled(self.scale));
            Some(Thing::new(self.spots.len() + i, format!("{title} {}", text.replace('\n', " ")), Role::Text, place))
        });
        let all = self.spots.iter().zip(buttons.chain(options)).enumerate();
        all.map(|(i, (spot, (name, role)))| {
            let place = on_screen(self.dialog.window, spot.place.scaled(self.scale));
            Thing::new(i, name, role, place).focused(self.focused == Some(i))
        })
        .chain(tips)
        .collect()
    }

    fn turn_to(&mut self, page: usize) -> Result<Option<Wish>> {
        // Going on without an answer takes the one that shows as chosen.
        let left = self.pages[self.page].question.as_ref().filter(|_| page != self.page);
        let skipped = left.and_then(|question| question.if_skipped.clone());
        self.page = page;
        self.place_spots();
        self.draw()?;
        Ok(skipped.map(Wish::Act))
    }

    pub fn key(&mut self, key: VIRTUAL_KEY, shift: bool) -> Result<Option<Wish>> {
        let count = self.spots.len();
        let go = |from: Option<usize>, back: bool| match from {
            None => {
                if back {
                    count - 1
                } else {
                    0
                }
            }
            Some(i) => (i + if back { count - 1 } else { 1 }) % count,
        };
        match key {
            VK_ESCAPE => return Ok(Some(Wish::Close)),
            VK_RETURN | VK_SPACE => return self.focused.filter(|i| *i < count).map_or(Ok(None), |i| self.choose(i)),
            VK_TAB => self.focused = Some(go(self.focused, shift)),
            VK_LEFT | VK_UP => self.focused = Some(go(self.focused, true)),
            VK_RIGHT | VK_DOWN => self.focused = Some(go(self.focused, false)),
            _ => return Ok(None),
        }
        self.draw()?;
        Ok(None)
    }

    // Drawing.

    fn place_spots(&mut self) {
        let page = |i: usize| Place { x: 12.0, y: HEADER + 6.0 + i as f32 * 38.0, width: SIDE - 24.0, height: 34.0 };
        let mut spots: Vec<Spot> =
            (0..self.pages.len()).map(|i| Spot { place: page(i), what: What::Page(i) }).collect();
        spots.push(if self.is_setup {
            Spot {
                place: Place { x: WIDTH - 24.0 - 96.0, y: HEIGHT - 50.0, width: 96.0, height: 34.0 },
                what: What::Next,
            }
        } else {
            Spot { place: Place { y: HEIGHT - 46.0, ..page(0) }, what: What::Original }
        });
        spots.push(Spot { place: CLOSE, what: What::Close });
        for (row, y) in self.rows() {
            match row {
                Row::Choice { options, .. } => {
                    for (option, place) in options.iter().zip(option_places(options, y + 24.0)) {
                        spots.push(Spot { place, what: What::Do(option.action.clone()) });
                    }
                }
                Row::Switch { action, .. } => spots.push(Spot {
                    place: Place { x: LEFT, y, width: ROOM, height: 48.0 },
                    what: What::Do(action.clone()),
                }),
                Row::Answer { replaces, .. } => {
                    spots.push(Spot { place: answer_place(y), what: What::Do(Action::ReplaceTaskbar(*replaces)) })
                }
                Row::Tip { .. } => (),
            }
        }
        self.spots = spots;
    }

    /// The open page's rows with how far down each one starts.
    fn rows(&self) -> Vec<(&Row, f32)> {
        let mut y = HEADER + 8.0;
        self.pages[self.page]
            .rows
            .iter()
            .map(|row| {
                let at = y;
                y += match row {
                    Row::Choice { options, .. } => {
                        option_places(options, 0.0).last().map_or(0.0, |place| place.y + place.height) + 24.0 + 20.0
                    }
                    Row::Switch { .. } => 48.0 + GAP,
                    Row::Answer { .. } | Row::Tip { .. } => ANSWER + GAP,
                };
                (row, at)
            })
            .collect()
    }

    fn write(&self, text: &str, font: Font, size: f32, widest: f32) -> Result<Text> {
        self.graphics.text(text, font, size * self.scale, widest * self.scale)
    }

    /// A place in whole pixels, so that nothing looks blurred.
    fn px(&self, place: Place) -> Place {
        let at = |v: f32| (v * self.scale).round();
        Place {
            x: at(place.x),
            y: at(place.y),
            width: at(place.x + place.width) - at(place.x),
            height: at(place.y + place.height) - at(place.y),
        }
    }

    fn put(&self, pen: &Pen, text: &Text, x: f32, middle: f32, argb: u32) -> Result<()> {
        pen.text(text, (x * self.scale).round(), (middle * self.scale - text.height / 2.0).round(), argb)
    }

    fn center(&self, pen: &Pen, text: &Text, place: Place, argb: u32) -> Result<()> {
        self.put(pen, text, place.x + (place.width - text.width / self.scale) / 2.0, place.y + place.height / 2.0, argb)
    }

    /// A name and what it means below it, both together in the middle of a card.
    fn put_both(&self, pen: &Pen, card: Place, x: f32, (name, font): (&str, Font), about: &str) -> Result<()> {
        let widest = card.x + card.width - x - 10.0;
        let (name, about) = (self.write(name, font, 13.0, widest)?, self.write(about, Font::Text, 11.0, widest)?);
        let (upper, lower) = (name.height / self.scale, about.height / self.scale);
        let middle = card.y + (card.height - lower) / 2.0;
        self.put(pen, &name, x, middle, LIGHT)?;
        self.put(pen, &about, x, middle + (upper + lower) / 2.0, FAINT_TEXT)
    }

    fn draw(&self) -> Result<()> {
        let scale = self.scale;
        let style = self.graphics.style();
        let surface = self.graphics.surface((WIDTH * scale).round(), (HEIGHT * scale).round())?;
        paint(&surface, |pen| {
            // The side with the pages is a little darker, inside the glass's edge.
            let inner = (style.radius - 1.5) * scale;
            pen.fill_left(self.px(Place { x: 1.5, y: 1.5, width: SIDE - 1.5, height: HEIGHT - 3.0 }), inner, SHADE)?;
            self.put(
                pen,
                &self.write(if self.is_setup { "Welcome" } else { "Customize" }, Font::Bold, 16.0, SIDE)?,
                22.0,
                31.0,
                LIGHT,
            )?;
            let page = &self.pages[self.page];
            let title = page.question.as_ref().map_or(page.name, |question| question.title);
            self.put(pen, &self.write(title, Font::Bold, 16.0, ROOM)?, LEFT, 31.0, LIGHT)?;
            for (i, spot) in self.spots.iter().enumerate() {
                let is_hovered = self.hovered == Some(i);
                let (symbol, name) = match spot.what {
                    What::Page(page) => {
                        if page == self.page {
                            pen.fill(self.px(spot.place), 8.0 * scale, CARD_HOVERED)?;
                            pen.fill(
                                self.px(Place { y: spot.place.y + 9.0, width: 3.0, height: 16.0, ..spot.place }),
                                1.5 * scale,
                                style.accent,
                            )?;
                        }
                        (self.pages[page].symbol, self.pages[page].name)
                    }
                    What::Next => {
                        pen.fill(self.px(spot.place), 8.0 * scale, if is_hovered { LIGHT } else { style.accent })?;
                        let name = if self.page + 1 < self.pages.len() { "Next" } else { "Done" };
                        self.center(pen, &self.write(name, Font::Bold, 13.0, spot.place.width)?, spot.place, DARK)?;
                        let tip = self.write(
                            if page.name == "Good to know" {
                                "See this again: right-click the dock, then Customize"
                            } else {
                                "Change this later: right-click the dock, then Customize"
                            },
                            Font::Text,
                            11.0,
                            ROOM - 110.0,
                        )?;
                        self.put(pen, &tip, LEFT, spot.place.y + spot.place.height / 2.0, FAINT_TEXT)?;
                        continue;
                    }
                    What::Original => ("\u{E7A7}", "Original look"),
                    What::Close => ("\u{E711}", ""),
                    What::Do(_) => continue,
                };
                if is_hovered {
                    pen.fill(self.px(spot.place), 8.0 * scale, CARD)?;
                }
                let middle = spot.place.y + spot.place.height / 2.0;
                let symbol = self.write(symbol, Font::Symbols, 14.0, 40.0)?;
                if name.is_empty() {
                    self.center(pen, &symbol, spot.place, LIGHT)?;
                } else {
                    self.put(pen, &symbol, spot.place.x + 12.0, middle, LIGHT)?;
                    self.put(
                        pen,
                        &self.write(name, Font::Text, 13.0, spot.place.width - 40.0)?,
                        spot.place.x + 36.0,
                        middle,
                        LIGHT,
                    )?;
                }
            }
            let mut spot = self.pages.len() + 2;
            for (row, y) in self.rows() {
                match row {
                    Row::Choice { name, options } => {
                        let chosen =
                            options.iter().find(|option| option.is_chosen && matches!(option.face, Face::Spot(_)));
                        let name = chosen.map_or(name.to_string(), |option| format!("{name}: {}", option.name));
                        self.put(pen, &self.write(&name, Font::Text, 12.0, ROOM)?, LEFT, y + 9.0, FAINT_TEXT)?;
                        for option in options {
                            self.draw_option(pen, option, self.spots[spot].place, self.hovered == Some(spot))?;
                            spot += 1;
                        }
                    }
                    Row::Switch { name, about, is_on, .. } => {
                        let place = self.spots[spot].place;
                        pen.fill(
                            self.px(place),
                            8.0 * scale,
                            if self.hovered == Some(spot) { CARD_HOVERED } else { CARD },
                        )?;
                        self.put(
                            pen,
                            &self.write(name, Font::Text, 13.0, ROOM - 90.0)?,
                            LEFT + 14.0,
                            place.y + 16.0,
                            LIGHT,
                        )?;
                        self.put(
                            pen,
                            &self.write(about, Font::Text, 11.0, ROOM - 90.0)?,
                            LEFT + 14.0,
                            place.y + 33.0,
                            FAINT_TEXT,
                        )?;
                        draw_switch(pen, place, scale, *is_on, self.graphics.style().accent)?;
                        spot += 1;
                    }
                    Row::Answer { name, about, replaces, is_chosen } => {
                        let place = self.spots[spot].place;
                        pen.fill(
                            self.px(place),
                            8.0 * scale,
                            if self.hovered == Some(spot) { CARD_HOVERED } else { CARD },
                        )?;
                        // A small screen with the dock, above the Windows taskbar if that stays.
                        let screen = Place { x: place.x + 14.0, y: place.y + 18.0, width: 64.0, height: 40.0 };
                        let taskbar = if *replaces { 0.0 } else { 6.0 };
                        let above = Place { height: screen.height - taskbar, ..screen };
                        draw_screen(pen, |place| self.px(place), above, DockEdge::Bottom, Along::Middle, style.accent)?;
                        let below = Place { y: above.y + above.height, height: taskbar, ..screen };
                        pen.fill(self.px(below), 0.0, 0xFFC3D0E2)?;
                        let x = screen.x + screen.width + 14.0;
                        self.put_both(pen, place, x, (name, if *is_chosen { Font::Bold } else { Font::Text }), about)?;
                        let (thick, edge) = self.edge(*is_chosen);
                        pen.outline(self.px(place), 8.0 * scale, thick, edge)?;
                        spot += 1;
                    }
                    Row::Tip { symbol, title, text } => {
                        let place = answer_place(y);
                        pen.fill(self.px(place), 8.0 * scale, CARD)?;
                        let beside = Place { width: 52.0, ..place };
                        self.center(pen, &self.write(symbol, Font::Symbols, 18.0, 40.0)?, beside, style.accent)?;
                        self.put_both(pen, place, place.x + beside.width, (title, Font::Bold), text)?;
                    }
                }
            }
            if let Some(spot) = self.focused.and_then(|i| self.spots.get(i)) {
                let place = Place {
                    x: spot.place.x - 2.5,
                    y: spot.place.y - 2.5,
                    width: spot.place.width + 5.0,
                    height: spot.place.height + 5.0,
                };
                pen.outline(self.px(place), 10.0 * scale, (1.5 * scale).round(), FOCUS)?;
            }
            Ok(())
        })?;
        self.dialog.content.SetBrush(&self.graphics.compositor.CreateSurfaceBrushWithSurface(&surface)?)
    }

    fn draw_option(&self, pen: &Pen, option: &Choice, place: Place, is_hovered: bool) -> Result<()> {
        let scale = self.scale;
        let accent = self.graphics.style().accent;
        if let Face::Spot(argb) = &option.face {
            let argb = *argb;
            let middle = ((place.x + place.width / 2.0) * scale, (place.y + place.height / 2.0) * scale);
            if option.is_chosen || is_hovered {
                pen.circle(middle, 17.0 * scale, if option.is_chosen { LIGHT } else { 0x60FFFFFF })?;
            }
            pen.circle(middle, 14.5 * scale, 0xFF77777A)?; // So that dark ones stand out.
            return pen.circle(middle, 13.5 * scale, argb);
        }
        let radius = 8.0 * scale;
        pen.fill(self.px(place), radius, if is_hovered { CARD_HOVERED } else { CARD })?;
        let (thick, edge) = self.edge(option.is_chosen);
        let name =
            self.write(&option.name, if option.is_chosen { Font::Bold } else { Font::Text }, 12.0, place.width - 8.0)?;
        let label = Place { y: place.y + place.height - 25.0, height: 22.0, ..place };
        match &option.face {
            Face::Words => self.center(pen, &name, place, LIGHT)?,
            Face::Corners(corners) => {
                let (size, width) = (18.0, name.width / scale);
                let x = place.x + (place.width - size - 8.0 - width) / 2.0;
                let y = place.y + (place.height - size) / 2.0;
                pen.corner(
                    self.px(Place { x, y, width: size, height: size }),
                    (corners.radius() * scale).max(1.0),
                    2.0 * scale,
                    LIGHT,
                )?;
                self.put(pen, &name, x + size + 8.0, place.y + place.height / 2.0, LIGHT)?;
            }
            Face::Screen(side, along) => {
                let screen =
                    Place { x: place.x + (place.width - 64.0) / 2.0, y: place.y + 10.0, width: 64.0, height: 40.0 };
                draw_screen(pen, |place| self.px(place), screen, *side, *along, accent)?;
                self.center(pen, &name, label, LIGHT)?;
            }
            Face::Scenery(kind) => {
                self.draw_scenery(pen, Place { height: place.height - 24.0, ..place }, *kind)?;
                self.center(pen, &name, label, LIGHT)?;
            }
            Face::Own(design) => {
                let block = (2.0 * scale).round().max(1.0);
                let seen = self.px(Place { height: place.height - 24.0, ..place });
                let count = |long: f32| (long / block).ceil();
                let (width, height) = (count(seen.width), count(seen.height));
                let picture = design.postcard(width as i32, height as i32).premultiplied();
                let all = Place { width: width * block, height: height * block, ..seen };
                pen.inside(self.px(place), |pen| {
                    pen.clipped(seen, |pen| pen.picture(&picture, width as i32, height as i32, all, true))
                })?;
                self.center(pen, &name, label, LIGHT)?;
            }
            Face::Symbol(symbol) => {
                let above = Place { height: place.height - 20.0, ..place };
                self.center(pen, &self.write(symbol, Font::Symbols, 18.0, 40.0)?, above, LIGHT)?;
                self.center(pen, &name, label, LIGHT)?;
            }
            Face::Spot(_) => (),
        }
        pen.outline(self.px(place), radius, thick, edge)
    }

    /// How thick the line around a card is, and its color.
    fn edge(&self, is_chosen: bool) -> (f32, u32) {
        if is_chosen {
            ((2.0 * self.scale).round(), self.graphics.style().accent)
        } else {
            (self.scale.round().max(1.0), CARD_EDGE)
        }
    }

    /// The real scenery around a small dock.
    fn draw_scenery(&self, pen: &Pen, place: Place, kind: Option<SceneKind>) -> Result<()> {
        const MARGIN: i32 = 30; // On both sides of the dock, see scene.rs.
        const DOCK: i32 = 14;
        let place = self.px(place);
        let cell = (1.6 * self.scale).round().max(1.0);
        let dock_width = (place.width / cell) as i32 - 2 * MARGIN;
        let mut scene = Scene::new(kind.unwrap_or(SceneKind::Snow), DockEdge::Bottom, dock_width, DOCK);
        let (width, height) = (scene.width(), scene.height());
        let y = place.y + place.height - (scene.dock_y + DOCK) as f32 * cell;
        let dock = Place {
            x: place.x + scene.dock_x as f32 * cell,
            y: y + scene.dock_y as f32 * cell,
            width: dock_width as f32 * cell,
            height: DOCK as f32 * cell,
        };
        pen.fill(dock, 4.0 * cell, 0xC0101012)?;
        pen.outline(dock, 4.0 * cell, cell, 0x5CFFFFFF)?;
        if kind.is_some() {
            let picture = Place { x: place.x, y, width: width as f32 * cell, height: height as f32 * cell };
            pen.inside(place, |pen| pen.picture(scene.draw(1.0, true, false), width, height, picture, true))?;
        }
        Ok(())
    }
}

fn answer_place(y: f32) -> Place {
    Place { x: LEFT, y, width: ROOM, height: ANSWER }
}

/// Where a row's options go: as many beside each other as fit well.
fn option_places(options: &[Choice], top: f32) -> Vec<Place> {
    let (columns, height) = match options.first().map(|option| &option.face) {
        Some(Face::Spot(_)) => {
            return (0..options.len())
                .map(|i| Place { x: LEFT + i as f32 * 44.0, y: top, width: 36.0, height: 36.0 })
                .collect()
        }
        Some(Face::Screen(..)) => (4, 80.0),
        Some(Face::Scenery(_)) => (2, 90.0),
        Some(Face::Own(_) | Face::Symbol(_)) => (3, 74.0),
        _ => (options.len().clamp(1, 4), 34.0),
    };
    let width = (ROOM - (columns - 1) as f32 * GAP) / columns as f32;
    (0..options.len())
        .map(|i| Place {
            x: LEFT + (i % columns) as f32 * (width + GAP),
            y: top + (i / columns) as f32 * (height + GAP),
            width,
            height,
        })
        .collect()
}

/// A small screen in blocks, with the dock as a bright bar.
fn draw_screen(
    pen: &Pen,
    px: impl Fn(Place) -> Place,
    screen: Place,
    side: DockEdge,
    along: Along,
    accent: u32,
) -> Result<()> {
    const BLOCK: f32 = 4.0;
    pen.fill(px(screen), 0.0, 0xFF3B4A63)?;
    pen.fill(px(Place { y: screen.y + screen.height - 12.0, height: 12.0, ..screen }), 0.0, 0xFF33405A)?;
    let long = if is_upright(side) { 20.0 } else { 32.0 };
    let at = |from: f32, room: f32| match along {
        Along::Start => from + BLOCK / 2.0,
        Along::Middle => from + (room - long) / 2.0,
        Along::End => from + room - long - BLOCK / 2.0,
    };
    let bar = match side {
        DockEdge::Bottom => Place {
            x: at(screen.x, screen.width),
            y: screen.y + screen.height - 1.5 * BLOCK,
            width: long,
            height: BLOCK,
        },
        DockEdge::Top => Place { x: at(screen.x, screen.width), y: screen.y + BLOCK / 2.0, width: long, height: BLOCK },
        DockEdge::Left => {
            Place { x: screen.x + BLOCK / 2.0, y: at(screen.y, screen.height), width: BLOCK, height: long }
        }
        DockEdge::Right => Place {
            x: screen.x + screen.width - 1.5 * BLOCK,
            y: at(screen.y, screen.height),
            width: BLOCK,
            height: long,
        },
    };
    pen.fill(px(bar), 0.0, accent)
}

/// At the right end of a row, square like the pixel art: a block in a slot.
pub fn draw_switch(pen: &Pen, row: Place, scale: f32, is_on: bool, accent: u32) -> Result<()> {
    const WIDTH: f32 = 28.0;
    const HEIGHT: f32 = 14.0;
    let px = |x: f32, y: f32, width: f32, height: f32| Place {
        x: (x * scale).round(),
        y: (y * scale).round(),
        width: (width * scale).round(),
        height: (height * scale).round(),
    };
    let (x, y) = (row.x + row.width - 14.0 - WIDTH, row.y + (row.height - HEIGHT) / 2.0);
    pen.fill(px(x, y, WIDTH, HEIGHT), 0.0, if is_on { accent } else { 0x40FFFFFF })?;
    let block = if is_on { x + WIDTH - 13.0 } else { x + 2.0 };
    pen.fill(px(block, y + 2.0, 11.0, 10.0), 0.0, 0xFFF6F8FC)?;
    pen.fill(px(block, y + 10.0, 11.0, 2.0), 0.0, 0xFFC3D0E2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_fits_and_shows_one_choice_per_row() {
        let app = |i: i32| FoundApp { key: i.to_string(), name: i.to_string(), about: "" };
        let extras = Extras { starts_with_windows: Some(false), reads_claude: Some(true) };
        let setup = setup_pages(&Settings::default(), extras, &(0..6).map(app).collect::<Vec<_>>(), false);
        let own: Vec<Kept> = (0..9).map(|i| (i.to_string(), Design::from(&crate::starters::STARTERS[0]))).collect();
        let own = OwnScenes { all: &own, in_use: Some("7") };
        for (page, most) in pages(&Settings::default(), extras, own)
            .into_iter()
            .chain(pages(&Settings::default(), extras, OwnScenes::default()))
            .map(|page| (page, HEIGHT))
            .chain(setup.into_iter().map(|page| (page, HEIGHT - 50.0)))
        {
            let mut y = HEADER + 8.0;
            let answers = page.rows.iter().filter_map(|row| match row {
                Row::Answer { is_chosen, .. } => Some(*is_chosen),
                _ => None,
            });
            assert_eq!(answers.filter(|is_chosen| *is_chosen).count(), page.question.is_some() as usize);
            for row in &page.rows {
                y += match row {
                    Row::Choice { name, options } => {
                        assert!(
                            page.name == "Widgets"
                                || page.name == "Scenery"
                                || options.iter().filter(|option| option.is_chosen).count() == 1,
                            "{name}"
                        );
                        let places = option_places(options, y + 24.0);
                        assert!(places.iter().all(|place| place.x + place.width <= WIDTH - 20.0), "{name}");
                        places.last().unwrap().y + places[0].height + 20.0 - y
                    }
                    Row::Switch { .. } => 48.0 + GAP,
                    Row::Answer { .. } | Row::Tip { .. } => ANSWER + GAP,
                };
            }
            assert!(y <= most, "{} is {y} high", page.name);
        }
    }

    #[test]
    fn the_answer_to_the_taskbar_question_is_the_one_that_shows_as_chosen() {
        let chosen = |hide_taskbar: bool, is_answered: bool| {
            let mut settings = Settings::for_new_person(false);
            settings.hide_taskbar = hide_taskbar;
            let page = setup_pages(&settings, Extras::default(), &[], is_answered).remove(0);
            let yes = matches!(page.rows[0], Row::Answer { replaces: true, is_chosen: true, .. });
            let skipped = page.question.unwrap().if_skipped;
            (yes, skipped)
        };
        assert_eq!(chosen(false, false), (true, Some(Action::ReplaceTaskbar(true))), "not answered yet");
        assert_eq!(chosen(false, true), (false, None), "no, or switched off later");
        assert_eq!(chosen(true, true), (true, None));
    }
}
