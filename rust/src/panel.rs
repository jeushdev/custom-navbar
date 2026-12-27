//! The dock's own Start menu: search, pinned apps, recent files, all apps and power. It shows itself in the dock's window,
//! behind the dock, and has an empty window of its own that takes the mouse and the keyboard.
use crate::design::Theme;
use crate::dock::Action;
use crate::files::{self, RecentFile};
use crate::graphics::{color, paint, Font, Graphics, Pen, Place, Text, LIGHT};
use crate::icon::Icon;
use crate::input::{self, animates};
use crate::lookup::{Lookup, News, Pretend};
use crate::menu;
use crate::motion::Motion;
use crate::power::Power;
use crate::readable::{on_screen, Role, Thing};
use crate::scene::DockEdge;
use crate::scenery::Scenery;
use crate::search::{self, Entry, Target};
use crate::text_box::{TextBox, Typed};
use crate::usage;
use crate::view::milliseconds;
use crate::watch::local_day;
use crate::windows_list::Window;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::UNIX_EPOCH;
use windows::core::{h, w, Interface, Result, PWSTR};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::UI::Composition::*;

const WIDTH: f32 = 560.0;
const HEIGHT: f32 = 600.0;
const GAP: f32 = 10.0;
const ROOM_FOR_SCENERY: f32 = 60.0;
const FAINT_TEXT: u32 = 0xB4F2F2F5;
const HINT_TEXT: u32 = 0x90F2F2F5;

// Places in the panel, in units.
const SEARCH: Place = Place { x: 19.5, y: 19.5, width: WIDTH - 39.0, height: 36.0 };
const SEARCH_TEXT: Place = Place { x: SEARCH.x + 41.0, y: SEARCH.y + 1.0, width: SEARCH.width - 57.0, height: 34.0 };
const FOOTER: f32 = 46.0;
const LIST_TOP: f32 = 65.5;
const LIST_LEFT: f32 = 19.5;
const LIST_WIDTH: f32 = 519.0;
const SCROLL_BAR: f32 = 548.5;
const SCROLL_STEP: f32 = 78.0;

/// What can be clicked, or reached with the keyboard.
#[derive(Clone, Debug, PartialEq)]
enum What {
    Entry(Entry),
    AllRecent,
    Account,
    Power,
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Pinned,
    Wide,
    Result,
    Link,
}

struct Tile {
    place: Place,
    what: What,
    look: Look,
}

/// What the panel wants the dock to do.
pub enum Wish {
    Act(Action),
    Menu(RECT, Vec<menu::Entry<Action>>),
    Dismiss,
}

#[derive(Clone, Copy, PartialEq)]
enum Hold {
    Text,
    ScrollBar { mouse: f32, scroll: f32 },
}

pub struct Panel {
    pub window: HWND,
    pub root: ContainerVisual,
    pub scenery: Scenery,
    pub motion: Motion,
    pub is_open: bool,
    pub previous: Window, // Had the focus before.
    graphics: Graphics,
    body: ContainerVisual,
    frame: SpriteVisual,      // The search box and what is below the list.
    frame_marks: ShapeVisual, // What the mouse or keyboard is on there.
    typed: SpriteVisual,
    caret: SpriteVisual,
    list: ContainerVisual,
    scroller: ContainerVisual,
    marks: ShapeVisual,
    content: SpriteVisual,
    bar: SpriteVisual,
    scale: f32,
    height: f32,
    place: RECT, // On the screen.
    lookup: Lookup,
    is_test: bool,
    user: String,
    apps: Vec<(String, String)>,
    recent: Vec<RecentFile>,
    icons: HashMap<String, Option<Arc<Icon>>>,
    text: TextBox,
    text_scroll: f32,
    half_letter: Option<u16>, // Windows sends rare letters in two halves.
    search_number: u32,
    results: Vec<(Option<&'static str>, Entry)>, // With the heading of the group it starts.
    tiles: Vec<Tile>,                            // First those in the list, then those below it.
    listed: usize,
    list_height: f32,
    scroll: f32,
    hovered: Option<usize>,
    focused: Option<usize>,
    selected: usize,
    held: Option<Hold>,
}

impl Panel {
    pub fn new(
        graphics: &Graphics,
        window: HWND,
        timer: (HWND, usize),
        news: (HWND, u32),
        pretend: Option<Pretend>,
    ) -> Result<Self> {
        let compositor = &graphics.compositor;
        let is_test = pretend.is_some();
        let container = || compositor.CreateContainerVisual();
        let sprite = || compositor.CreateSpriteVisual();
        let (root, body, list, scroller) = (container()?, container()?, container()?, container()?);
        let (frame, typed, caret, content, bar) = (sprite()?, sprite()?, sprite()?, sprite()?, sprite()?);
        let (marks, frame_marks) = (compositor.CreateShapeVisual()?, compositor.CreateShapeVisual()?);
        list.SetClip(&compositor.CreateInsetClip()?)?;
        scroller.Children()?.InsertAtTop(&marks)?;
        scroller.Children()?.InsertAtTop(&content)?;
        list.Children()?.InsertAtTop(&scroller)?;
        caret.SetBrush(&compositor.CreateColorBrushWithColor(color(LIGHT))?)?;
        let scenery = Scenery::new(graphics, timer.0, timer.1)?;
        root.Children()?.InsertAtTop(&body)?;
        root.Children()?.InsertAtTop(&scenery.visual)?;
        root.SetIsVisible(false)?;
        let lookup = Lookup::start(Window(news.0 .0 as isize), news.1, pretend);
        Ok(Panel {
            window,
            root,
            scenery,
            motion: Motion::new(1.0),
            is_open: false,
            previous: Window(0),
            graphics: graphics.clone(),
            body,
            frame,
            frame_marks,
            typed,
            caret,
            list,
            scroller,
            marks,
            content,
            bar,
            scale: 1.0,
            height: HEIGHT,
            place: RECT::default(),
            lookup,
            is_test,
            user: if is_test { "Example".into() } else { display_name() },
            apps: vec![],
            recent: vec![],
            icons: HashMap::new(),
            text: TextBox::default(),
            text_scroll: 0.0,
            half_letter: None,
            search_number: 0,
            results: vec![],
            tiles: vec![],
            listed: 0,
            list_height: 0.0,
            scroll: 0.0,
            hovered: None,
            focused: None,
            selected: 0,
            held: None,
        })
    }

    /// Looks up what takes time, so the panel opens at once.
    pub fn prepare(&self, start_pinned: &Option<Vec<String>>) {
        self.lookup.prepare(start_pinned.is_none());
    }

    pub fn place(&self) -> RECT {
        self.place
    }

    /// Whether the search has an answer, and how many things there are to click.
    pub fn counts(&self) -> (usize, usize) {
        (self.results.len(), self.tiles.len())
    }

    fn is_searching(&self) -> bool {
        !self.text.text().trim().is_empty()
    }

    fn px(&self, units: f32) -> i32 {
        (units * self.scale).round() as i32
    }

    // Opening and closing.

    #[allow(clippy::too_many_arguments)]
    /// Gets ready to slide in from behind the dock. The area is where the dock's window is on the screen.
    pub fn open(
        &mut self,
        dock: RECT,
        edge: DockEdge,
        theme: &Theme,
        area: RECT,
        scale: f32,
        pins: &[String],
        covered: impl Fn(RECT) -> bool,
    ) -> Result<()> {
        if scale != self.scale {
            self.icons.clear();
            self.motion = Motion::new(scale as f64);
        }
        self.scale = scale;
        self.is_open = true;
        self.place = self.place_beside(dock, edge, area);
        self.height = (self.place.bottom - self.place.top) as f32 / scale;
        let place = shifted(self.place, -area.left, -area.top);
        self.build(place)?;
        self.text.clear();
        (self.focused, self.hovered, self.scroll, self.selected, self.held) = (None, None, 0.0, 0, None);
        self.show_typed()?;
        self.show_list(pins)?;

        let scene_edge = if matches!(edge, DockEdge::Left | DockEdge::Right) { DockEdge::Bottom } else { edge };
        self.scenery.surround(place, theme, scene_edge, scale)?;
        let around = self.scenery.place();
        self.scenery.set_calm(covered(shifted(around, area.left, area.top)))?;
        self.scenery.regrow()?;
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        let away = match edge {
            DockEdge::Bottom => (0, height - around.top),
            DockEdge::Top => (0, -around.bottom.max(place.bottom)),
            DockEdge::Left => (-around.right, 0),
            DockEdge::Right => (width - around.left, 0),
        };
        self.motion.set_place((away.0 as f64, away.1 as f64), (0.0, 0.0));
        self.root.SetIsVisible(true)?;
        self.motion.slide(true);
        self.step(0.0)?;
        self.lookup.prepare(false);
        Ok(())
    }

    fn place_beside(&self, dock: RECT, edge: DockEdge, area: RECT) -> RECT {
        let (width, gap, room) = (self.px(WIDTH), self.px(GAP), self.px(ROOM_FOR_SCENERY));
        let free = match edge {
            DockEdge::Top => area.bottom - dock.bottom,
            DockEdge::Bottom => dock.top - area.top,
            _ => area.bottom - area.top,
        };
        let height = self.px(HEIGHT).min(free - gap - room);
        let left = ((dock.left + dock.right - width) / 2).min(area.right - width - gap).max(area.left + gap);
        let top = ((dock.top + dock.bottom - height) / 2).min(area.bottom - height - gap).max(area.top + room);
        let (left, top) = match edge {
            DockEdge::Bottom => (left, dock.top - gap - height),
            DockEdge::Top => (left, dock.bottom + gap),
            DockEdge::Left => (dock.right + gap, top),
            DockEdge::Right => (dock.left - gap - width, top),
        };
        RECT { left, top, right: left + width, bottom: top + height }
    }

    pub fn dismiss(&mut self) {
        if std::mem::take(&mut self.is_open) {
            self.scenery.set_moving(false);
            self.held = None;
            self.motion.slide(false);
        }
    }

    /// Moves it on. Returns whether it still moves.
    pub fn step(&mut self, seconds: f64) -> Result<bool> {
        if !animates() {
            self.motion.finish();
        }
        let (x, y) = self.motion.step(seconds, (0.0, 0.0));
        self.root.SetOffset(Vector3 { X: x as f32, Y: y as f32, Z: 0.0 })?;
        Ok(self.motion.is_moving())
    }

    /// Frees its pictures once it is out of sight.
    pub fn put_away(&mut self) -> Result<()> {
        self.root.SetIsVisible(false)?;
        for picture in [&self.content, &self.frame, &self.typed] {
            picture.SetBrush(None)?;
        }
        self.body.Children()?.RemoveAll()?;
        self.scenery.clear()
    }

    // Drawing. Units become whole pixels, so nothing looks blurred.

    fn pixels(&self, place: Place) -> Place {
        let at = |v: f32| (v * self.scale).round();
        Place {
            x: at(place.x),
            y: at(place.y),
            width: at(place.x + place.width) - at(place.x),
            height: at(place.y + place.height) - at(place.y),
        }
    }

    fn write(&self, text: &str, font: Font, size: f32, widest: f32) -> Result<Text> {
        self.graphics.text(text, font, size * self.scale, widest * self.scale)
    }

    fn put(&self, visual: &Visual, place: Place) -> Result<()> {
        let place = self.pixels(place);
        visual.SetOffset(Vector3 { X: place.x, Y: place.y, Z: 0.0 })?;
        visual.SetSize(Vector2 { X: place.width, Y: place.height })
    }

    fn list_place(&self) -> Place {
        Place { x: LIST_LEFT, y: LIST_TOP, width: LIST_WIDTH, height: self.height - LIST_TOP - FOOTER - 5.5 }
    }

    fn build(&mut self, place: RECT) -> Result<()> {
        let (width, height) = ((place.right - place.left) as f32, (place.bottom - place.top) as f32);
        self.body.SetOffset(Vector3 { X: place.left as f32, Y: place.top as f32, Z: 0.0 })?;
        self.body.SetSize(Vector2 { X: width, Y: height })?;
        let parts = self.body.Children()?;
        parts.RemoveAll()?;
        parts.InsertAtTop(&self.graphics.glass(width, height, self.scale)?)?;
        let whole = Place { x: 0.0, y: 0.0, width: WIDTH, height: self.height };
        self.put(&self.frame.cast()?, whole)?;
        self.put(&self.frame_marks.cast()?, whole)?;
        self.put(&self.typed.cast()?, SEARCH_TEXT)?;
        self.put(&self.list.cast()?, self.list_place())?;
        parts.InsertAtTop(&self.frame)?;
        parts.InsertAtTop(&self.frame_marks)?;
        parts.InsertAtTop(&self.typed)?;
        parts.InsertAtTop(&self.caret)?;
        parts.InsertAtTop(&self.list)?;
        parts.InsertAtTop(&self.bar)?;
        self.show_frame(width, height)
    }

    /// The search box, and below the list the account and power buttons.
    fn show_frame(&mut self, width: f32, height: f32) -> Result<()> {
        let scale = self.scale;
        let footer = Place { x: 1.5, y: self.height - 1.5 - FOOTER, width: WIDTH - 3.0, height: FOOTER };
        let search = self.write("\u{E721}", Font::Symbols, 14.0, 40.0)?;
        let (person, name, power) = (
            self.write("\u{E77B}", Font::Symbols, 15.0, 40.0)?,
            self.write(&self.user, Font::Text, 12.0, 300.0)?,
            self.write("\u{E7E8}", Font::Symbols, 16.0, 40.0)?,
        );
        let [account_place, power_place] = self.footer_places(name.width / scale);
        let surface = self.graphics.surface(width, height)?;
        paint(&surface, |pen| {
            let place = self.pixels(SEARCH);
            pen.fill(place, 18.0 * scale, 0x40000000)?;
            pen.outline(place, 18.0 * scale, scale.round().max(1.0), 0x40FFFFFF)?;
            let middle = |place: Place, text: &Text| (place.y + (place.height - text.height) / 2.0).round();
            pen.text(&search, place.x + (15.0 * scale).round(), middle(place, &search), LIGHT)?;
            pen.fill_below(self.pixels(footer), (self.graphics.style().radius - 1.5) * scale, 0x26000000)?;
            pen.fill(self.pixels(Place { height: 1.0 / scale, ..footer }), 0.0, 0x26FFFFFF)?;
            let place = self.pixels(account_place);
            pen.text(&person, place.x + (8.0 * scale).round(), middle(place, &person), LIGHT)?;
            pen.text(&name, place.x + (33.0 * scale).round(), middle(place, &name), LIGHT)?;
            let place = self.pixels(power_place);
            pen.text(&power, (place.x + (place.width - power.width) / 2.0).round(), middle(place, &power), LIGHT)
        })?;
        self.frame.SetBrush(&self.graphics.compositor.CreateSurfaceBrushWithSurface(&surface)?)
    }

    fn footer_places(&self, name_width: f32) -> [Place; 2] {
        let y = self.height - 1.5 - FOOTER + 8.0;
        [
            Place { x: 17.5, y, width: name_width + 41.0, height: 30.0 },
            Place { x: WIDTH - 17.5 - 34.0, y, width: 34.0, height: 30.0 },
        ]
    }

    /// What is typed, with the caret, or the hint.
    fn show_typed(&mut self) -> Result<()> {
        let scale = self.scale;
        let place = self.pixels(SEARCH_TEXT);
        let shown = self.text.text();
        let text = self.write(
            if self.text.is_empty() { "Search apps, files and settings" } else { &shown },
            Font::Text,
            13.0,
            10_000.0,
        )?;
        let at = |letter| if self.text.is_empty() { Ok(0.0) } else { text.letter_start(&shown, letter) };
        let (caret, (start, end)) = (at(self.text.caret)?, self.text.selection());
        let (start, end) = (at(start)?, at(end)?);
        let room = place.width - 2.0 * scale;
        self.text_scroll = self.text_scroll.min(caret).max(caret - room).min((text.width - room).max(0.0));
        let y = ((place.height - text.height) / 2.0).round();
        let surface = self.graphics.surface(place.width, place.height)?;
        paint(&surface, |pen| {
            if end > start {
                pen.fill(
                    Place { x: start - self.text_scroll, y, width: end - start, height: text.height },
                    2.0 * scale,
                    0x803D8BDB,
                )?;
            }
            pen.text(&text, -self.text_scroll.round(), y, if self.text.is_empty() { HINT_TEXT } else { LIGHT })
        })?;
        self.typed.SetBrush(&self.graphics.compositor.CreateSurfaceBrushWithSurface(&surface)?)?;

        let thick = scale.round().max(1.0);
        self.caret.SetOffset(Vector3 { X: place.x + (caret - self.text_scroll).round(), Y: place.y + y, Z: 0.0 })?;
        self.caret.SetSize(Vector2 { X: thick, Y: text.height.round() })?;
        self.caret.SetIsVisible(self.focused.is_none())?;
        // Windows' compositor lets it blink, so the dock can sleep.
        let blink = self.graphics.compositor.CreateScalarKeyFrameAnimation()?;
        let step = self.graphics.compositor.CreateStepEasingFunction()?;
        blink.InsertKeyFrame(0.0, 1.0)?;
        blink.InsertKeyFrameWithEasingFunction(0.5, 0.0, &step)?;
        blink.InsertKeyFrameWithEasingFunction(1.0, 1.0, &step)?;
        blink.SetDuration(milliseconds(1060))?;
        blink.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        self.caret.StartAnimation(h!("Opacity"), &blink)
    }

    // The list.

    fn show_list(&mut self, pins: &[String]) -> Result<()> {
        let kept = self.focused.and_then(|i| self.tiles.get(i)).map(|tile| (tile.what.clone(), tile.look));
        let mut headings = vec![];
        self.tiles = if self.is_searching() {
            self.lay_out_results(&mut headings)
        } else {
            self.lay_out_home(pins, &mut headings)?
        };
        self.listed = self.tiles.len();
        let name_width = self.write(&self.user, Font::Text, 12.0, 300.0)?.width / self.scale;
        let [account, power] = self.footer_places(name_width);
        self.tiles.push(Tile { place: account, what: What::Account, look: Look::Link });
        self.tiles.push(Tile { place: power, what: What::Power, look: Look::Link });
        self.focused =
            kept.and_then(|(what, look)| self.tiles.iter().position(|tile| tile.what == what && tile.look == look));
        self.hovered = None;
        self.load_missing_icons();
        self.draw_list(&headings)?;
        self.scroll_to(self.scroll, false)?;
        self.show_marks()
    }

    fn lay_out_home(&mut self, pins: &[String], headings: &mut Vec<(&'static str, f32)>) -> Result<Vec<Tile>> {
        let mut tiles = vec![];
        let mut y = 4.0;
        headings.push(("Pinned", y));
        y += 24.0;
        let find = |key: &String| self.apps.iter().find(|(known, _)| known.to_lowercase() == key.to_lowercase());
        let pinned: Vec<Entry> = pins.iter().filter_map(find).map(|(key, name)| Entry::app(key, name)).collect();
        let rows = pinned.len().div_ceil(6);
        for (i, entry) in pinned.into_iter().enumerate() {
            let place = Place {
                x: (i % 6) as f32 * LIST_WIDTH / 6.0,
                y: y + (i / 6) as f32 * 78.0,
                width: LIST_WIDTH / 6.0,
                height: 78.0,
            };
            tiles.push(Tile { place, what: What::Entry(entry), look: Look::Pinned });
        }
        y += rows as f32 * 78.0;
        if !self.recent.is_empty() {
            y += 12.0;
            headings.push(("Recent files", y + 3.0));
            tiles.push(Tile {
                place: Place { x: LIST_WIDTH - 60.0, y, width: 56.0, height: 23.0 },
                what: What::AllRecent,
                look: Look::Link,
            });
            y += 27.0;
            let files = self.recent.iter().map(|file| Entry::file(&file.path, ago(file))).collect();
            y = two_columns(files, y, 46.0, &mut tiles);
        }
        y += 12.0;
        headings.push(("All apps", y));
        let apps = self.apps.iter().map(|(key, name)| Entry::app(key, name)).collect();
        self.list_height = two_columns(apps, y + 24.0, 39.0, &mut tiles);
        Ok(tiles)
    }

    fn lay_out_results(&mut self, headings: &mut Vec<(&'static str, f32)>) -> Vec<Tile> {
        let mut y = 0.0;
        let mut tiles = vec![];
        for (heading, entry) in &self.results {
            if let Some(heading) = heading {
                headings.push((heading, y + 8.0));
                y += 30.0;
            }
            let height = if entry.detail.is_empty() { 38.0 } else { 45.0 };
            tiles.push(Tile {
                place: Place { x: 0.0, y, width: LIST_WIDTH, height },
                what: What::Entry(entry.clone()),
                look: Look::Result,
            });
            y += height;
        }
        self.list_height = y;
        tiles
    }

    fn load_missing_icons(&mut self) {
        let mut wanted = vec![];
        for tile in &self.tiles[..self.listed] {
            let What::Entry(entry) = &tile.what else { continue };
            let (what, is_app) = match &entry.target {
                Target::App(key) => (key, true),
                Target::File(path) => (path, false),
                _ => continue,
            };
            if !self.icons.contains_key(what) {
                self.icons.insert(what.clone(), None);
                wanted.push((what.clone(), is_app));
            }
        }
        if !wanted.is_empty() {
            self.lookup.load_icons(wanted, self.px(30.0));
        }
    }

    fn draw_list(&mut self, headings: &[(&'static str, f32)]) -> Result<()> {
        const TALLEST: f32 = 16_000.0; // Pictures can't be larger.
        let scale = self.scale;
        let size = self.pixels(Place { x: 0.0, y: 0.0, width: LIST_WIDTH + 6.0, height: self.list_height.max(1.0) });
        let surface = self.graphics.surface(size.width, size.height.min(TALLEST))?;
        paint(&surface, |pen| {
            for (heading, y) in headings {
                pen.text(
                    &self.write(heading, Font::Bold, 13.0, 300.0)?,
                    (8.0 * scale).round(),
                    (y * scale).round(),
                    LIGHT,
                )?;
            }
            for tile in &self.tiles[..self.listed] {
                self.draw_tile(pen, tile)?;
            }
            Ok(())
        })?;
        self.content.SetBrush(&self.graphics.compositor.CreateSurfaceBrushWithSurface(&surface)?)?;
        let size = Vector2 { X: size.width, Y: size.height.min(TALLEST) };
        self.content.SetSize(size)?;
        self.marks.SetSize(size)
    }

    fn draw_tile(&self, pen: &Pen, tile: &Tile) -> Result<()> {
        let (scale, place) = (self.scale, tile.place);
        let at = |x: f32, y: f32| ((x * scale).round(), (y * scale).round());
        let What::Entry(entry) = &tile.what else {
            let text = self.write("Show all", Font::Text, 12.0, 100.0)?;
            let (x, y) = at(place.x + 6.0, place.y + 3.0);
            return pen.text(&text, x, y, LIGHT);
        };
        if tile.look == Look::Pinned {
            self.draw_icon(pen, entry, place.x + (place.width - 30.0) / 2.0, place.y + 9.5, 30.0)?;
            let name = self.graphics.two_lines(&entry.name, 11.0 * scale, (place.width - 9.0) * scale)?;
            let (x, y) = at(place.x + 4.5, place.y + 43.5);
            return pen.text(&name, x, y, LIGHT);
        }
        let (side, before, size, inside) =
            if tile.look == Look::Result { (26.0, 12.0, 13.0, 8.0) } else { (24.0, 10.0, 12.0, 9.5) };
        self.draw_icon(pen, entry, place.x + inside, place.y + (place.height - side) / 2.0, side)?;
        let x = place.x + inside + side + before;
        let room = place.x + place.width - inside - x;
        let name = self.write(&entry.name, Font::Text, size, room)?;
        let detail = self.write(&entry.detail, Font::Text, 11.0, room)?;
        let below = if entry.detail.is_empty() { 0.0 } else { detail.height };
        let y = ((place.y + place.height / 2.0) * scale - (name.height + below) / 2.0).round();
        pen.text(&name, (x * scale).round(), y, LIGHT)?;
        pen.text(&detail, (x * scale).round(), (y + name.height).round(), FAINT_TEXT)
    }

    fn draw_icon(&self, pen: &Pen, entry: &Entry, x: f32, y: f32, side: f32) -> Result<()> {
        let place = self.pixels(Place { x, y, width: side, height: side });
        if let Some(symbol) = entry.symbol() {
            let symbol = self.write(symbol, Font::Symbols, 18.0, side)?;
            return pen.text(
                &symbol,
                (place.x + (place.width - symbol.width) / 2.0).round(),
                (place.y + (place.height - symbol.height) / 2.0).round(),
                LIGHT,
            );
        }
        let (Target::App(what) | Target::File(what)) = &entry.target else { return Ok(()) };
        match self.icons.get(what) {
            Some(Some(icon)) => pen.icon(
                icon,
                Place { width: place.width.min(place.height), height: place.width.min(place.height), ..place },
            ),
            _ => Ok(()),
        }
    }

    /// Lights up what the mouse is on, what is selected and what the keyboard is on.
    fn show_marks(&mut self) -> Result<()> {
        let compositor = &self.graphics.compositor;
        self.marks.Shapes()?.Clear()?;
        self.frame_marks.Shapes()?.Clear()?;
        let selected = self.is_searching().then_some(self.selected);
        for (i, tile) in self.tiles.iter().enumerate() {
            let is_result = tile.look == Look::Result;
            let fill = if is_result && selected == Some(i) {
                0x2CFFFFFF
            } else if self.hovered == Some(i) {
                if is_result {
                    0x14FFFFFF
                } else {
                    0x1FFFFFFF
                }
            } else {
                0
            };
            let has_focus = self.focused == Some(i);
            if fill == 0 && !has_focus {
                continue;
            }
            let mut place = tile.place;
            if tile.look == Look::Wide {
                (place.width, place.height) = (place.width - 4.0, place.height - 2.0);
            }
            let place = self.pixels(place);
            let inset = if has_focus { 0.75 * self.scale } else { 0.0 };
            let shape = compositor.CreateRoundedRectangleGeometry()?;
            shape.SetOffset(Vector2 { X: place.x + inset, Y: place.y + inset })?;
            shape.SetSize(Vector2 { X: place.width - 2.0 * inset, Y: place.height - 2.0 * inset })?;
            shape.SetCornerRadius(Vector2 { X: 8.0 * self.scale, Y: 8.0 * self.scale })?;
            let shape = compositor.CreateSpriteShapeWithGeometry(&shape)?;
            if fill != 0 {
                shape.SetFillBrush(&compositor.CreateColorBrushWithColor(color(fill))?)?;
            }
            if has_focus {
                shape.SetStrokeBrush(&compositor.CreateColorBrushWithColor(color(0xA0FFFFFF))?)?;
                shape.SetStrokeThickness(1.5 * self.scale)?;
            }
            (if i < self.listed { &self.marks } else { &self.frame_marks }).Shapes()?.Append(&shape)?;
        }
        Ok(())
    }

    fn most_scroll(&self) -> f32 {
        (self.list_height - self.list_place().height).max(0.0)
    }

    fn scroll_to(&mut self, to: f32, smoothly: bool) -> Result<()> {
        self.scroll = to.clamp(0.0, self.most_scroll());
        let place = self.list_place();
        let all = self.list_height.max(place.height);
        let bar =
            Place { x: SCROLL_BAR, y: place.y, width: 6.0, height: (place.height * place.height / all).max(24.0) };
        let down =
            if self.most_scroll() > 0.0 { self.scroll / self.most_scroll() * (place.height - bar.height) } else { 0.0 };
        self.bar.SetIsVisible(self.most_scroll() > 0.0)?;
        let size = self.pixels(bar);
        self.bar.SetSize(Vector2 { X: size.width, Y: size.height })?;
        let surface = self.graphics.surface(size.width, size.height)?;
        paint(&surface, |pen| pen.fill(Place { x: 0.0, y: 0.0, ..size }, size.width / 2.0, 0x50FFFFFF))?;
        self.bar.SetBrush(&self.graphics.compositor.CreateSurfaceBrushWithSurface(&surface)?)?;
        for (visual, x, y) in [
            (self.scroller.cast::<Visual>()?, 0.0, -(self.scroll * self.scale).round()),
            (self.bar.cast()?, size.x, ((bar.y + down) * self.scale).round()),
        ] {
            let goal = Vector3 { X: x, Y: y, Z: 0.0 };
            if smoothly && animates() {
                let glide = self.graphics.compositor.CreateVector3KeyFrameAnimation()?;
                glide.InsertKeyFrame(1.0, goal)?;
                glide.SetDuration(milliseconds(140))?;
                visual.StartAnimation(h!("Offset"), &glide)?;
            } else {
                visual.StopAnimation(h!("Offset"))?;
                visual.SetOffset(goal)?;
            }
        }
        Ok(())
    }

    fn scroll_into_view(&mut self, i: usize) -> Result<()> {
        if i >= self.listed {
            return Ok(());
        }
        let (tile, height) = (self.tiles[i].place, self.list_place().height);
        let above = if i == 0 { 0.0 } else { tile.y - 4.0 };
        self.scroll_to(self.scroll.max(tile.y + tile.height + 4.0 - height).min(above), true)
    }

    // News from the lookup.

    /// Returns pins that were read from Windows, for the settings.
    pub fn read_news(&mut self, pins: &[String]) -> Result<Option<Vec<String>>> {
        let mut found_pins = None;
        let mut has_changed = false;
        while let Some(news) = self.lookup.news() {
            match news {
                News::Apps(apps) => has_changed |= std::mem::replace(&mut self.apps, apps) != self.apps,
                News::Recent(files) => has_changed |= std::mem::replace(&mut self.recent, files) != self.recent,
                News::Pins(pins) => found_pins = Some(pins),
                News::Icons(icons) => {
                    self.icons.extend(icons);
                    has_changed = true
                }
                News::Files(number, files) if number == self.search_number && !files.is_empty() => {
                    self.find(files.iter().map(|path| Entry::file(path, files::folder_of(path))).collect());
                    has_changed = true;
                }
                News::Files(..) => (),
            }
        }
        if !self.is_open {
            // It loads the icons before it is needed.
            if has_changed {
                self.tiles = self.lay_out_home(found_pins.as_deref().unwrap_or(pins), &mut vec![])?;
                self.listed = self.tiles.len();
                self.load_missing_icons();
            }
        } else if has_changed || found_pins.is_some() {
            self.show_list(found_pins.as_deref().unwrap_or(pins))?;
        }
        Ok(found_pins)
    }

    fn find(&mut self, files: Vec<Entry>) {
        let typed = self.text.text();
        let text = typed.trim();
        let kept = (!files.is_empty())
            .then(|| self.results.get(self.selected).map(|(_, entry)| entry.target.clone()))
            .flatten();
        let found = search::find(&self.apps, text);
        let mut groups =
            vec![("Apps", found.apps), ("Settings", found.pages), ("Files", files), ("Web", vec![Entry::web(text)])];
        if found.pages_first {
            groups.swap(0, 1);
        }
        self.results = groups
            .into_iter()
            .flat_map(|(heading, entries)| {
                entries.into_iter().enumerate().map(move |(i, entry)| ((i == 0).then_some(heading), entry))
            })
            .collect();
        // Files come in a little later. What was already chosen stays so, unless it was only the web search.
        let kept = kept.filter(|target| !matches!(target, Target::Web(_)));
        self.selected =
            kept.and_then(|target| self.results.iter().position(|(_, entry)| entry.target == target)).unwrap_or(0);
    }

    fn text_changed(&mut self, pins: &[String]) -> Result<()> {
        self.focused = None;
        self.search_number += 1;
        if self.is_searching() {
            self.find(vec![]);
            self.lookup.search(self.search_number, self.text.text().trim());
        } else {
            self.results.clear();
        }
        self.scroll = 0.0;
        self.show_typed()?;
        self.show_list(pins)
    }

    pub fn pins_changed(&mut self, pins: &[String]) -> Result<()> {
        if self.is_open {
            self.show_list(pins)
        } else {
            Ok(())
        }
    }

    // The keyboard.

    pub fn letter(&mut self, unit: u16, pins: &[String]) -> Result<()> {
        let units: Vec<u16> = self.half_letter.take().into_iter().chain([unit]).collect();
        let Some(Ok(letter)) = char::decode_utf16(units).next() else {
            self.half_letter = Some(unit);
            return Ok(());
        };
        // Typing always goes to the search box, except that a space opens what the keyboard is on.
        if letter.is_control() || (letter == ' ' && self.focused.is_some()) {
            return Ok(());
        }
        self.text.insert(letter.encode_utf8(&mut [0; 4]));
        self.text_changed(pins)
    }

    pub fn key(&mut self, key: VIRTUAL_KEY, shift: bool, control: bool, pins: &[String]) -> Result<Option<Wish>> {
        let searching = self.is_searching();
        match key {
            VK_ESCAPE => return Ok(Some(Wish::Dismiss)),
            VK_UP | VK_DOWN if searching => {
                let last = self.results.len() - 1;
                self.selected =
                    if key == VK_DOWN { (self.selected + 1).min(last) } else { self.selected.saturating_sub(1) };
                self.show_marks()?;
                self.scroll_into_view(self.selected)?;
            }
            VK_RETURN if searching => {
                return Ok(self
                    .results
                    .get(self.selected)
                    .map(|(_, entry)| Wish::Act(Action::Run(entry.target.clone()))))
            }
            VK_DOWN if self.focused.is_none() => self.focus((self.listed > 0).then_some(0))?,
            VK_TAB if !searching => {
                let count = self.tiles.len();
                let next = match (self.focused, shift) {
                    (None, false) => Some(0),
                    (None, true) => Some(count - 1),
                    (Some(i), false) => Some(i + 1).filter(|i| *i < count),
                    (Some(i), true) => i.checked_sub(1),
                };
                self.focus(next)?;
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN if self.focused.is_some() => {
                let next = self.focused.and_then(|i| self.neighbour(i, key));
                if next.is_some() || key == VK_UP {
                    self.focus(next)?; // Up from the first row is the search box.
                }
            }
            VK_RETURN | VK_SPACE if self.focused.is_some() => return Ok(self.focused.and_then(|i| self.click_tile(i))),
            _ if self.focused.is_none() => match self.text.press(key, shift, control) {
                Typed::Nothing => (),
                Typed::Moved => self.show_typed()?,
                Typed::Changed => self.text_changed(pins)?,
                Typed::Copy(text) => self.copy(&text),
                Typed::Cut(text) => {
                    self.copy(&text);
                    self.text_changed(pins)?
                }
                Typed::Paste => {
                    if let Some(text) = input::clipboard_text(self.window).filter(|_| !self.is_test) {
                        self.text.insert(&text);
                        self.text_changed(pins)?;
                    }
                }
            },
            _ => (),
        }
        Ok(None)
    }

    fn copy(&self, text: &str) {
        if !self.is_test {
            input::set_clipboard_text(self.window, text);
        }
    }

    fn focus(&mut self, tile: Option<usize>) -> Result<()> {
        self.focused = tile;
        self.caret.SetIsVisible(tile.is_none())?;
        self.show_marks()?;
        match tile {
            Some(i) => self.scroll_into_view(i),
            None => self.scroll_to(0.0, true),
        }
    }

    /// The nearest tile in this direction, first of all one straight ahead.
    fn neighbour(&self, from: usize, key: VIRTUAL_KEY) -> Option<usize> {
        let middle = |i: usize| {
            let place = self.tiles[i].place;
            // What is below the list counts as below everything in it.
            let y = if i < self.listed { place.y } else { place.y + self.list_height };
            (place.x + place.width / 2.0, y + place.height / 2.0)
        };
        let (x, y) = middle(from);
        (0..self.tiles.len())
            .filter(|i| *i != from)
            .filter_map(|i| {
                let (to_x, to_y) = middle(i);
                let (ahead, aside) = match key {
                    VK_LEFT => (x - to_x, y - to_y),
                    VK_RIGHT => (to_x - x, y - to_y),
                    VK_UP => (y - to_y, x - to_x),
                    _ => (to_y - y, x - to_x),
                };
                let is_sideways = matches!(key, VK_LEFT | VK_RIGHT);
                (ahead > 5.0 && (!is_sideways || aside.abs() < 20.0)).then_some((i, ahead * 4.0 + aside.abs()))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    // The mouse. Places are in pixels from the panel's top left corner.

    fn tile_at(&self, x: f32, y: f32) -> Option<usize> {
        let (x, y) = (x / self.scale, y / self.scale);
        let list = self.list_place();
        if list.contains(x, y) || (x >= list.x && x < SCROLL_BAR && y >= list.y && y < list.y + list.height) {
            return self.tiles[..self.listed]
                .iter()
                .position(|tile| tile.place.contains(x - list.x, y - list.y + self.scroll));
        }
        self.tiles[self.listed..].iter().position(|tile| tile.place.contains(x, y)).map(|i| i + self.listed)
    }

    pub fn is_on_text(&self, x: f32, y: f32) -> bool {
        SEARCH_TEXT.contains(x / self.scale, y / self.scale)
    }

    /// Returns what the mouse is on now.
    pub fn mouse_moved(&mut self, x: f32, y: f32) -> Result<Option<usize>> {
        match self.held {
            Some(Hold::Text) => {
                let letter = self.letter_at(x)?;
                self.text.move_to(letter, true);
                self.show_typed()?;
            }
            Some(Hold::ScrollBar { mouse, scroll }) => {
                let place = self.list_place();
                let bar = (place.height * place.height / self.list_height).max(24.0);
                let moved = (y / self.scale - mouse) / (place.height - bar) * self.most_scroll();
                self.scroll_to(scroll + moved, false)?;
            }
            None => {
                let over = self.tile_at(x, y);
                if over != self.hovered {
                    self.hovered = over;
                    self.show_marks()?;
                }
            }
        }
        Ok(self.hovered)
    }

    pub fn mouse_left(&mut self) -> Result<()> {
        self.hovered = None;
        self.show_marks()
    }

    fn letter_at(&self, x: f32) -> Result<usize> {
        let shown = self.text.text();
        self.write(&shown, Font::Text, 13.0, 10_000.0)?
            .nearest_letter(&shown, x - self.pixels(SEARCH_TEXT).x + self.text_scroll)
    }

    pub fn press(&mut self, x: f32, y: f32, twice: bool) -> Result<()> {
        if self.is_on_text(x, y) {
            let letter = self.letter_at(x)?;
            self.focused = None;
            if twice {
                self.text.select_all();
            } else {
                self.text.move_to(letter, false);
            }
            self.held = (!twice).then_some(Hold::Text);
            self.show_typed()?;
            self.show_marks()?;
        } else if x / self.scale >= SCROLL_BAR - 4.0
            && self.most_scroll() > 0.0
            && y / self.scale >= LIST_TOP
            && y / self.scale < LIST_TOP + self.list_place().height
        {
            self.held = Some(Hold::ScrollBar { mouse: y / self.scale, scroll: self.scroll });
        }
        Ok(())
    }

    pub fn release(&mut self, x: f32, y: f32) -> Option<Wish> {
        if self.held.take().is_some() {
            return None;
        }
        self.click_tile(self.tile_at(x, y)?)
    }

    pub fn wheel(&mut self, turned: f32) -> Result<()> {
        self.scroll_to(self.scroll - turned * SCROLL_STEP, true)
    }

    /// Where it is on the screen.
    pub fn tile_place(&self, i: usize) -> Option<RECT> {
        let mut place = self.tiles.get(i)?.place;
        if i < self.listed {
            (place.x, place.y) = (place.x + LIST_LEFT, place.y + LIST_TOP - self.scroll);
        }
        let place = self.pixels(place);
        let (left, top) = (self.place.left + place.x as i32, self.place.top + place.y as i32);
        Some(RECT { left, top, right: left + place.width as i32, bottom: top + place.height as i32 })
    }

    /// The name of something whose name may not fit, and where it is on the screen.
    pub fn tip(&self, i: usize) -> Option<(String, RECT)> {
        let tile = self.tiles.get(i)?;
        let text = match &tile.what {
            What::Entry(entry) if tile.look == Look::Pinned => entry.name.clone(),
            What::Account => "Account".into(),
            What::Power => "Power".into(),
            _ => return None,
        };
        Some((text, self.tile_place(i)?))
    }

    /// For screen readers: the search box, then all tiles.
    pub fn things(&self) -> Vec<Thing> {
        let focused = if self.is_searching() { Some(self.selected) } else { self.focused };
        let search = on_screen(self.window, self.pixels(SEARCH));
        let mut all = vec![Thing::new(0, "Search", Role::Field(self.text.text()), search).focused(focused.is_none())];
        for (i, tile) in self.tiles.iter().enumerate() {
            let name = match &tile.what {
                What::Entry(entry) if entry.detail.is_empty() => entry.name.clone(),
                What::Entry(entry) => format!("{}, {}", entry.name, entry.detail),
                What::AllRecent => "Show all recent files".into(),
                What::Account => format!("Account of {}", self.user),
                What::Power => "Power".into(),
            };
            // One that is scrolled out of sight has no place.
            let place = self.tile_place(i).filter(|_| i >= self.listed || self.is_in_sight(tile.place));
            all.push(Thing::new(i + 1, name, Role::Button, place.unwrap_or_default()).focused(focused == Some(i)));
        }
        all
    }

    fn is_in_sight(&self, place: Place) -> bool {
        let middle = place.y + place.height / 2.0 - self.scroll;
        (0.0..self.list_place().height).contains(&middle)
    }

    /// Acts like a click on one of these.
    pub fn use_thing(&mut self, id: usize) -> Result<Option<Wish>> {
        match id.checked_sub(1) {
            Some(i) => Ok(self.click_tile(i)),
            None => self.focus(None).map(|_| None),
        }
    }

    fn click_tile(&mut self, i: usize) -> Option<Wish> {
        let place = self.tile_place(i)?;
        let entry = |text: &str, action| menu::Entry::new(text, action);
        Some(match &self.tiles.get(i)?.what {
            What::Entry(entry) => Wish::Act(Action::Run(entry.target.clone())),
            What::AllRecent => {
                Wish::Act(Action::Run(Target::File(files::recent_folder().to_string_lossy().into_owned())))
            }
            What::Account => Wish::Menu(
                place,
                vec![
                    entry("Account settings", Action::Run(Target::Page("yourinfo".into()))),
                    entry("Lock", Action::Power(Power::Lock)),
                    entry("Sign out", Action::Power(Power::SignOut)),
                ],
            ),
            What::Power => Wish::Menu(
                place,
                vec![
                    entry("Sleep", Action::Power(Power::Sleep)),
                    entry("Restart", Action::Power(Power::Restart)),
                    entry("Shut down", Action::Power(Power::ShutDown)),
                ],
            ),
        })
    }

    /// The menu of an app or file.
    pub fn right_click(
        &self,
        x: f32,
        y: f32,
        start_pins: &[String],
        dock_pins: &[String],
    ) -> Option<Vec<menu::Entry<Action>>> {
        let What::Entry(entry) = &self.tiles.get(self.tile_at(x, y)?)?.what else { return None };
        let mut entries = vec![menu::Entry::new("Open", Action::Run(entry.target.clone()))];
        match &entry.target {
            Target::App(key) => {
                let same = |pin: &String| pin.to_lowercase() == key.to_lowercase();
                let others = || start_pins.iter().filter(|pin| !same(pin)).cloned();
                if !key.contains('!') {
                    // Store apps can't run as administrator.
                    entries.push(menu::Entry::new("Run as administrator", Action::RunAsAdministrator(key.clone())));
                }
                entries.push(menu::Entry::Line);
                if start_pins.iter().any(same) {
                    if !same(&start_pins[0]) {
                        entries.push(menu::Entry::new(
                            "Move to front",
                            Action::PinInStart(std::iter::once(key.clone()).chain(others()).collect()),
                        ));
                    }
                    entries.push(menu::Entry::new("Unpin from Start", Action::PinInStart(others().collect())));
                } else {
                    entries.push(menu::Entry::new(
                        "Pin to Start",
                        Action::PinInStart(others().chain([key.clone()]).collect()),
                    ));
                }
                let in_dock = dock_pins.iter().any(same);
                entries.push(menu::Entry::new(
                    if in_dock { "Unpin from dock" } else { "Pin to dock" },
                    Action::Pin(key.clone(), !in_dock),
                ));
            }
            Target::File(path) => entries.push(menu::Entry::new("Show in folder", Action::ShowInFolder(path.clone()))),
            _ => (),
        }
        Some(entries)
    }
}

fn two_columns(entries: Vec<Entry>, y: f32, height: f32, tiles: &mut Vec<Tile>) -> f32 {
    let rows = entries.len().div_ceil(2);
    for (i, entry) in entries.into_iter().enumerate() {
        let place = Place {
            x: (i % 2) as f32 * LIST_WIDTH / 2.0,
            y: y + (i / 2) as f32 * height,
            width: LIST_WIDTH / 2.0,
            height,
        };
        tiles.push(Tile { place, what: What::Entry(entry), look: Look::Wide });
    }
    y + rows as f32 * height
}

fn shifted(place: RECT, x: i32, y: i32) -> RECT {
    RECT { left: place.left + x, top: place.top + y, right: place.right + x, bottom: place.bottom + y }
}

fn ago(file: &RecentFile) -> String {
    let used = file.used.duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs() as i64);
    let minutes = (usage::now() - used) / 60;
    match minutes {
        ..1 => "Just now".into(),
        1..60 => format!("{minutes}m ago"),
        60..1440 => format!("{}h ago", minutes / 60),
        1440..2880 => "Yesterday".into(),
        _ => local_day(used),
    }
}

fn display_name() -> String {
    let mut name = [0u16; 256];
    let mut length = name.len() as u32;
    let found = unsafe { GetUserNameExW(NameDisplay, PWSTR(name.as_mut_ptr()), &mut length) }.as_bool() && length > 0;
    if found {
        String::from_utf16_lossy(&name[..length as usize])
    } else {
        std::env::var("USERNAME").unwrap_or_default()
    }
}

pub const CLASS: windows::core::PCWSTR = w!("Dockcraft Start");
