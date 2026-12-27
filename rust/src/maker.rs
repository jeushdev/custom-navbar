//! The scene maker without its window: what is on each page, and what a click, a key or a drag does to the scene. A change
//! counts at once and is kept at once, so there is nothing to save. `maker_window.rs` draws this and passes the input on.
use crate::canvas::Canvas;
use crate::design::*;
use crate::graphics::Place;
use crate::look::Tint;
use crate::own_art::stamp;
use crate::scene::{DockEdge, Scene, SceneKind};
use crate::scene_files::Kept;
use crate::starters::{DRAWINGS, STARTERS};
use crate::status_art;
use crate::text_box::{TextBox, Typed};
use std::sync::Arc;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub const WIDTH: f32 = 860.0;
pub const HEIGHT: f32 = 640.0;
pub const SIDE: f32 = 164.0; // The list of pages.
const LEFT: f32 = SIDE + 20.0;
const ROOM: f32 = WIDTH - LEFT - 22.0;
const PREVIEW: Place = Place { x: LEFT, y: 58.0, width: ROOM, height: 130.0 };
const TOP: f32 = 202.0; // Below the preview.
const GAP: f32 = 8.0;
const TITLE: f32 = 22.0;
/// The most scenes of the person that fit on the first page.
const MOST_SHOWN: usize = 18;
const LONGEST_WISH: usize = 400;
const MOST_STEPS_BACK: usize = 100;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Start,
    Ask,
    Colors,
    Land,
    Draw,
    Share,
}

const PAGES: [(Page, &str, &str); 6] = [
    (Page::Start, "\u{E80F}", "Start"),
    (Page::Ask, "\u{E8BD}", "Ask AI"),
    (Page::Colors, "\u{E790}", "Colors"),
    (Page::Land, "\u{E8BA}", "Land and air"),
    (Page::Draw, "\u{E70F}", "Draw"),
    (Page::Share, "\u{E72D}", "Share"),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Field {
    Name,
    /// What an AI chat is asked for.
    Wish,
    /// The color as six digits.
    Digits,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Pencil,
    Eraser,
    Fill,
}

/// What can be clicked, or reached with the keyboard.
#[derive(Clone, PartialEq, Debug)]
pub enum What {
    Page(Page),
    Type(Field),
    Undo,
    Redo,
    Close,
    Own(String),
    Starter(usize),
    Surprise,
    Copy,
    CopyRequest,
    Paste,
    Slot(usize),
    /// How strong and how light the color is.
    Shade,
    Hue,
    Colors(usize),
    Glass(Tint),
    Ground(Ground),
    Hanging(Hanging),
    Air(Air),
    AltTab(AltTab),
    LowBattery(LowBattery),
    Part(Part),
    Grid,
    Ink(u8),
    Tool(Tool),
    Mirror,
    Clear,
    Drawing(usize),
    ShowFile,
    Delete,
}

/// How something on a page looks.
pub enum Show {
    Title(String),
    /// Smaller, on as many lines as it needs.
    Words(String),
    Message(String),
    Page(&'static str, &'static str),
    Button(String),
    /// The button to click next.
    MainButton(String),
    Symbol(&'static str),
    /// Pixel art at this many pixels per block, with a name below it.
    Card(Canvas, f32, String),
    Picture(Canvas, f32),
    /// Pixel art that fills the whole place.
    Filled(Canvas),
    Swatch(u32, String),
    /// Without a name.
    Ink(u32),
    Spot(u32),
    /// The hint shows while it is empty.
    Field(Field, &'static str),
    Grid,
}

pub struct Item {
    pub place: Place,
    pub show: Show,
    pub what: Option<What>,
    pub is_chosen: bool,
    /// Such as undo when there is nothing to undo.
    pub is_off: bool,
}

/// What the dock or the window has to do after a click.
#[derive(PartialEq, Debug)]
pub enum Deed {
    /// Keep the scene in its file and show it everywhere.
    Save,
    /// Make a file for the scene and put it on.
    New,
    Wear(String),
    Copy(String),
    Paste,
    ShowFile(String),
    Delete(String),
    Close,
}

pub struct Typing {
    pub field: Field,
    pub text: TextBox,
}

pub struct Maker {
    pub design: Design,
    /// The name of its file. None until something is changed.
    pub id: Option<String>,
    /// Nothing was changed by hand yet, so choosing another start takes its place.
    is_fresh: bool,
    pub own: Vec<Kept>,
    pub page: Page,
    past: Vec<Design>,
    next: Vec<Design>,
    pub part: Part,
    ink: u8,
    tool: Tool,
    pub mirrors: bool,
    slot: usize,
    /// The color of the slot as hue, strength and lightness, because black has no hue of its own.
    shade: [f32; 3],
    wish: String,
    pub typing: Option<Typing>,
    pub message: String,
    asks_to_delete: bool,
    /// What the mouse drags in, with the last spot of a drawing.
    held: Option<(What, (i32, i32))>,
    pub focused: Option<What>,
    /// The spot of the drawing that the keyboard is at.
    pub cursor: (usize, usize),
    chance: u32,
    /// The scale of the screen, so that blocks are whole pixels.
    pub scale: f32,
}

impl Maker {
    /// For a new scene that starts out like the one the dock wears.
    pub fn new(like: &Theme, own: Vec<Kept>, scale: f32) -> Self {
        let mut design = match like {
            Theme::Own(design) => Design::clone(design),
            Theme::Ready(SceneKind::Snow) => Design::from(&STARTERS[3]),
            Theme::Ready(SceneKind::Grass) => Design::from(&STARTERS[4]),
            Theme::Ready(SceneKind::CherryBlossom) => Design::from(&STARTERS[5]),
        };
        design.name = "My scene".into();
        let mut new = Maker {
            design,
            id: None,
            is_fresh: true,
            own,
            page: Page::Start,
            past: vec![],
            next: vec![],
            part: Part::Friend,
            ink: b'7',
            tool: Tool::Pencil,
            mirrors: false,
            slot: 0,
            shade: [0.0; 3],
            wish: String::new(),
            typing: None,
            message: String::new(),
            asks_to_delete: false,
            held: None,
            focused: None,
            cursor: (0, 0),
            chance: std::time::UNIX_EPOCH.elapsed().map_or(1, |time| time.subsec_nanos() | 1),
            scale,
        };
        new.take_shade();
        new
    }

    /// Goes on with a scene that has a file.
    pub fn go_on(&mut self, id: String, design: Design) {
        (self.id, self.design, self.is_fresh) = (Some(id), design, false);
        (self.past, self.next, self.typing) = (vec![], vec![], None);
        self.take_shade();
    }

    // Changes.

    fn remember(&mut self) {
        self.past.push(self.design.clone());
        if self.past.len() > MOST_STEPS_BACK {
            self.past.remove(0);
        }
    }

    fn change(&mut self, change: impl FnOnce(&mut Design)) -> Vec<Deed> {
        self.remember();
        change(&mut self.design);
        self.settle()
    }

    /// After something was changed. Nothing happens if it is the same as before.
    fn settle(&mut self) -> Vec<Deed> {
        if self.past.last() == Some(&self.design) {
            self.past.pop();
            return vec![];
        }
        self.next.clear();
        self.is_fresh = false;
        self.take_shade();
        self.keep()
    }

    fn keep(&self) -> Vec<Deed> {
        vec![if self.id.is_some() { Deed::Save } else { Deed::New }]
    }

    /// Another scene as a whole. It never takes the place of one that somebody worked on.
    fn start_from(&mut self, design: Design) -> Vec<Deed> {
        if self.is_fresh {
            let done = self.change(|now| *now = design);
            self.is_fresh = true;
            return done;
        }
        (self.id, self.design, self.is_fresh) = (None, design, true);
        (self.past, self.next) = (vec![], vec![]);
        self.take_shade();
        vec![Deed::New]
    }

    /// Goes a step back, or a step forward again.
    fn step(&mut self, back: bool) -> Vec<Deed> {
        let (from, to) = if back { (&mut self.past, &mut self.next) } else { (&mut self.next, &mut self.past) };
        let Some(design) = from.pop() else { return vec![] };
        to.push(std::mem::replace(&mut self.design, design));
        self.take_shade();
        self.keep()
    }

    /// Text from elsewhere, such as the answer of an AI chat.
    pub fn paste(&mut self, text: &str) -> Vec<Deed> {
        self.typing = None;
        match Design::read(text) {
            Ok(design) => {
                self.message = format!("Here is “{}”. You can change everything about it.", design.name);
                let done = self.start_from(design);
                self.is_fresh = false;
                done
            }
            Err(problem) => {
                self.message = problem;
                vec![]
            }
        }
    }

    fn any(&mut self, count: usize) -> usize {
        self.chance ^= self.chance << 13;
        self.chance ^= self.chance >> 17;
        self.chance ^= self.chance << 5;
        self.chance as usize % count
    }

    /// Parts of the starters, mixed. The land and the plants keep colors that belong together.
    fn surprise(&mut self) -> Design {
        let mut any = || Design::from(&STARTERS[self.any(STARTERS.len())]);
        let (mut new, plants, friend, tall, small) = (any(), any(), any(), any(), any());
        let (choices, sky, glass) = (any(), any(), any());
        new.colors[3..8].copy_from_slice(&plants.colors[3..8]);
        new.colors[8..11].copy_from_slice(&friend.colors[8..11]);
        for (part, from) in [(Part::Friend, &friend), (Part::Tall, &tall), (Part::Small, &small)] {
            new.set_drawing(part, from.drawing(part).clone());
        }
        (new.ground, new.hanging, new.air, new.glass) = (choices.ground, choices.hanging, sky.air, glass.glass);
        new.alt_tab = AltTab::ALL[self.any(AltTab::ALL.len())];
        new.low_battery = LowBattery::ALL[self.any(LowBattery::ALL.len())];
        new.name = format!("Surprise {}", 10 + self.any(90));
        new
    }

    // Colors.

    fn take_shade(&mut self) {
        let color = self.design.colors[self.slot];
        if color_of(self.shade) != color {
            let hue = self.shade[0];
            self.shade = shade_of(color);
            if self.shade[1] == 0.0 {
                self.shade[0] = hue; // Gray has none, so the strip stays where it is.
            }
        }
    }

    fn set_shade(&mut self, part: What, (x, y): (f32, f32)) {
        let (x, y) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
        match part {
            What::Hue => self.shade[0] = x * 359.9,
            _ => (self.shade[1], self.shade[2]) = (x, 1.0 - y),
        }
        self.design.colors[self.slot] = color_of(self.shade);
    }

    // Drawing.

    fn dot(&mut self, (x, y): (i32, i32)) {
        let (columns, rows) = self.part.size();
        if !(0..columns as i32).contains(&x) || !(0..rows as i32).contains(&y) {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        let letter = if self.tool == Tool::Eraser { b'.' } else { self.ink };
        if self.tool == Tool::Fill {
            return self.fill((x, y));
        }
        self.design.set_dot(self.part, x, y, letter);
        if self.mirrors {
            self.design.set_dot(self.part, columns - 1 - x, y, letter);
        }
    }

    fn fill(&mut self, start: (usize, usize)) {
        let letter_at = |design: &Design, part, (x, y): (usize, usize)| {
            design.drawing(part).get(y).and_then(|row| row.get(x)).copied()
        };
        let from = letter_at(&self.design, self.part, start);
        if from == Some(self.ink) {
            return;
        }
        let mut left = vec![start];
        while let Some((x, y)) = left.pop() {
            if letter_at(&self.design, self.part, (x, y)) == from {
                self.design.set_dot(self.part, x, y, self.ink);
                left.extend([(x + 1, y), (x, y + 1), (x.wrapping_sub(1), y), (x, y.wrapping_sub(1))]);
            }
        }
    }

    // Input. Places are in units of a screen at 100%.

    /// The middle of something that can be clicked.
    pub fn spot(&self, i: usize) -> Option<(f32, f32)> {
        let place = self.items().into_iter().filter(|item| item.what.is_some()).nth(i)?.place;
        Some((place.x + place.width / 2.0, place.y + place.height / 2.0))
    }

    fn place_of(&self, what: &What) -> Option<Place> {
        self.items().into_iter().find(|item| item.what.as_ref() == Some(what)).map(|item| item.place)
    }

    /// The spot of the drawing at this place, also beside it.
    fn grid_spot(&self, (x, y): (f32, f32)) -> (i32, i32) {
        let ((columns, rows), place) = (self.part.size(), self.place_of(&What::Grid).unwrap_or_default());
        let at = |from: f32, long: f32, count: usize| (from / long.max(1.0) * count as f32).floor() as i32;
        (at(x - place.x, place.width, columns), at(y - place.y, place.height, rows))
    }

    pub fn press(&mut self, what: Option<What>, at: (f32, f32)) -> Vec<Deed> {
        self.focused = None;
        let mut deeds = if what.as_ref() == self.typing.as_ref().map(|typing| What::Type(typing.field)).as_ref() {
            vec![] // The caret moves, and nothing else.
        } else {
            self.finish_typing(true)
        };
        match what {
            Some(What::Grid) => {
                self.remember();
                let spot = self.grid_spot(at);
                self.held = Some((What::Grid, spot));
                self.dot(spot);
            }
            Some(what @ (What::Shade | What::Hue)) => {
                self.remember();
                self.held = Some((what, (0, 0)));
                self.drag(at);
            }
            Some(what) => deeds.extend(self.choose(what)),
            None => (),
        }
        deeds
    }

    pub fn is_dragging(&self) -> bool {
        self.held.is_some()
    }

    pub fn drag(&mut self, at: (f32, f32)) {
        match self.held.clone() {
            Some((What::Grid, (from_x, from_y))) => {
                let (x, y) = self.grid_spot(at);
                let steps = (x - from_x).abs().max((y - from_y).abs());
                if self.tool != Tool::Fill {
                    // A fast mouse skips spots.
                    for i in 1..=steps {
                        let between =
                            |from: i32, to: i32| from + ((to - from) as f32 * i as f32 / steps as f32).round() as i32;
                        self.dot((between(from_x, x), between(from_y, y)));
                    }
                }
                self.held = Some((What::Grid, (x, y)));
            }
            Some((what, _)) => {
                let place = self.place_of(&what).unwrap_or_default();
                self.set_shade(
                    what,
                    ((at.0 - place.x) / place.width.max(1.0), (at.1 - place.y) / place.height.max(1.0)),
                );
            }
            None => (),
        }
    }

    pub fn release(&mut self) -> Vec<Deed> {
        self.held.take().map_or(vec![], |_| self.settle())
    }

    pub fn choose(&mut self, what: What) -> Vec<Deed> {
        self.message.clear();
        let asked_to_delete = std::mem::take(&mut self.asks_to_delete);
        match what {
            What::Page(page) => self.page = page,
            What::Type(field) => self.start_typing(field),
            What::Undo => return self.step(true),
            What::Redo => return self.step(false),
            What::Close => return vec![Deed::Close],
            What::Own(id) => {
                let known = self.own.iter().find(|(own, _)| *own == id && self.id.as_ref() != Some(own));
                if let Some((id, design)) = known.cloned() {
                    self.go_on(id.clone(), design);
                    return vec![Deed::Wear(id)];
                }
            }
            What::Starter(i) => return self.start_from(Design::from(&STARTERS[i])),
            What::Surprise => {
                let design = self.surprise();
                return self.start_from(design);
            }
            What::Copy => {
                self.message = "Copied. Paste it in a chat for somebody, and they can paste it in their maker.".into();
                return vec![Deed::Copy(self.design.text())];
            }
            What::CopyRequest => {
                self.message = "Copied. Now paste it in an AI chat.".into();
                return vec![Deed::Copy(Design::request(&self.wish, &self.design))];
            }
            What::Paste => return vec![Deed::Paste],
            What::Slot(slot) => {
                self.slot = slot;
                self.take_shade();
            }
            What::Shade | What::Hue => (),
            What::Colors(i) => {
                return self.change(|design| design.colors = Design::from(&STARTERS[i]).colors);
            }
            What::Glass(tint) => return self.change(|design| design.glass = tint),
            What::Ground(ground) => return self.change(|design| design.ground = ground),
            What::Hanging(hanging) => return self.change(|design| design.hanging = hanging),
            What::Air(air) => return self.change(|design| design.air = air),
            What::AltTab(alt_tab) => return self.change(|design| design.alt_tab = alt_tab),
            What::LowBattery(low) => return self.change(|design| design.low_battery = low),
            What::Part(part) => {
                self.part = part;
                self.cursor = (0, 0);
                self.ink = b"75f"[part as usize];
            }
            What::Grid => {
                self.remember();
                self.dot((self.cursor.0 as i32, self.cursor.1 as i32));
                return self.settle();
            }
            What::Ink(ink) => {
                self.ink = ink;
                if self.tool == Tool::Eraser {
                    self.tool = Tool::Pencil;
                }
            }
            What::Tool(tool) => self.tool = tool,
            What::Mirror => self.mirrors ^= true,
            What::Clear => {
                let part = self.part;
                return self.change(|design| design.set_drawing(part, vec![]));
            }
            What::Drawing(i) => {
                let part = self.part;
                return self.change(|design| {
                    design.set_drawing(part, Design::from(&STARTERS[i]).drawing(part).clone());
                });
            }
            What::ShowFile => return self.id.clone().map(Deed::ShowFile).into_iter().collect(),
            What::Delete if asked_to_delete => return self.id.clone().map(Deed::Delete).into_iter().collect(),
            What::Delete => self.asks_to_delete = true,
        }
        vec![]
    }

    fn start_typing(&mut self, field: Field) {
        if self.typing.as_ref().is_some_and(|typing| typing.field == field) {
            return;
        }
        let text = self.text_of(field);
        self.typing = Some(Typing { field, text: TextBox::with(&text, field == Field::Wish) });
    }

    pub fn text_of(&self, field: Field) -> String {
        match field {
            Field::Name => self.design.name.clone(),
            Field::Wish => self.wish.clone(),
            Field::Digits => hex(self.design.colors[self.slot]),
        }
    }

    pub fn finish_typing(&mut self, keep: bool) -> Vec<Deed> {
        let Some(typing) = self.typing.take() else { return vec![] };
        let text = typing.text.text();
        match typing.field {
            Field::Wish => self.wish = text.trim().chars().take(LONGEST_WISH).collect(),
            _ if !keep => (),
            Field::Name => {
                if !text.trim().is_empty() {
                    let was_fresh = self.is_fresh;
                    let done = self.change(|design| design.name = clean_name(&text));
                    self.is_fresh = was_fresh && done.is_empty();
                    return done;
                }
            }
            Field::Digits => {
                if let Some(color) = read_color(&text) {
                    let slot = self.slot;
                    return self.change(|design| design.colors[slot] = color);
                }
            }
        }
        vec![]
    }

    pub fn type_text(&mut self, text: &str) {
        if let Some(typing) = &mut self.typing {
            typing.text.insert(text);
        }
    }

    pub fn key(&mut self, key: VIRTUAL_KEY, shift: bool, control: bool) -> Vec<Deed> {
        if let Some(typing) = &mut self.typing {
            match key {
                VK_ESCAPE => return self.finish_typing(false),
                VK_RETURN if typing.field == Field::Wish => typing.text.insert("\n"),
                VK_RETURN => return self.finish_typing(true),
                VK_TAB => {
                    self.focused = Some(What::Type(typing.field));
                    let done = self.finish_typing(true);
                    self.move_focus(shift);
                    return done;
                }
                _ => match typing.text.press(key, shift, control) {
                    Typed::Copy(text) | Typed::Cut(text) => return vec![Deed::Copy(text)],
                    Typed::Paste => return vec![Deed::Paste],
                    Typed::Nothing | Typed::Moved | Typed::Changed => (),
                },
            }
            return vec![];
        }
        match key {
            VK_Z if control => return self.step(!shift),
            VK_Y if control => return self.step(false),
            VK_V if control => return vec![Deed::Paste],
            VK_ESCAPE => return vec![Deed::Close],
            VK_TAB => self.move_focus(shift),
            VK_RETURN | VK_SPACE => {
                let focused = self.focused.clone().filter(|what| self.place_of(what).is_some());
                return focused.map_or(vec![], |what| self.choose(what));
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
                let across = (key == VK_RIGHT) as i32 - (key == VK_LEFT) as i32;
                let down = (key == VK_DOWN) as i32 - (key == VK_UP) as i32;
                return self.arrow(across, down);
            }
            _ => (),
        }
        vec![]
    }

    fn arrow(&mut self, across: i32, down: i32) -> Vec<Deed> {
        match self.focused.clone() {
            Some(What::Grid) => {
                let (columns, rows) = self.part.size();
                let go = |at: usize, by: i32, count: usize| (at as i32 + by).clamp(0, count as i32 - 1) as usize;
                self.cursor = (go(self.cursor.0, across, columns), go(self.cursor.1, down, rows));
                vec![]
            }
            Some(what @ (What::Shade | What::Hue)) => {
                self.remember();
                let [hue, strong, light] = self.shade;
                let from = if what == What::Hue { (hue / 360.0, 0.0) } else { (strong, 1.0 - light) };
                self.set_shade(what, (from.0 + across as f32 * 0.02, from.1 + down as f32 * 0.02));
                self.settle()
            }
            _ => {
                self.move_focus(across + down < 0);
                vec![]
            }
        }
    }

    fn move_focus(&mut self, back: bool) {
        let all: Vec<What> = self.items().into_iter().filter_map(|item| item.what).collect();
        let at = self.focused.as_ref().and_then(|focused| all.iter().position(|what| what == focused));
        let next = match at {
            None if back => all.len() - 1,
            None => 0,
            Some(i) => (i + if back { all.len() - 1 } else { 1 }) % all.len(),
        };
        self.focused = all.into_iter().nth(next);
    }

    // What is on the pages.

    /// Pixels per block of pixel art, for blocks of this size.
    fn block(&self, size: f32) -> f32 {
        (size * self.scale).round().max(1.0)
    }

    /// As many blocks as fill a place of this size.
    fn blocks(&self, width: f32, height: f32, size: f32) -> (i32, i32) {
        let count = |long: f32| (long * self.scale / self.block(size)).ceil() as i32;
        (count(width), count(height))
    }

    pub fn items(&self) -> Vec<Item> {
        let mut all = List(vec![]);
        for (i, (page, symbol, name)) in PAGES.into_iter().enumerate() {
            let place = Place { x: 12.0, y: 62.0 + i as f32 * 40.0, width: SIDE - 24.0, height: 36.0 };
            all.put(place, Show::Page(symbol, name), What::Page(page), self.page == page);
        }
        all.put(
            Place { x: LEFT, y: 14.0, width: 300.0, height: 32.0 },
            Show::Field(Field::Name, "Name"),
            What::Type(Field::Name),
            false,
        );
        for (i, (symbol, what, is_off)) in [
            ("\u{E7A7}", What::Undo, self.past.is_empty()),
            ("\u{E7A6}", What::Redo, self.next.is_empty()),
            ("\u{E711}", What::Close, false),
        ]
        .into_iter()
        .enumerate()
        {
            let place = Place { x: WIDTH - 118.0 + i as f32 * 36.0, y: 14.0, width: 32.0, height: 32.0 };
            all.put(place, Show::Symbol(symbol), what, false);
            all.0.last_mut().unwrap().is_off = is_off;
        }
        all.show(PREVIEW, Show::Picture(self.preview(), self.block(2.0)));
        match self.page {
            Page::Start => self.start_page(&mut all),
            Page::Ask => self.ask_page(&mut all),
            Page::Colors => self.colors_page(&mut all),
            Page::Land => self.land_page(&mut all),
            Page::Draw => self.draw_page(&mut all),
            Page::Share => self.share_page(&mut all),
        }
        let place = Place { x: LEFT, y: HEIGHT - 36.0, width: ROOM, height: 22.0 };
        all.show(place, Show::Message(self.message.clone()));
        all.0
    }

    /// Cards beside each other, as many in a row as given. Returns where the next row can start.
    fn cards(
        &self,
        all: &mut List,
        (left, top, room): (f32, f32, f32),
        (columns, high): (usize, f32),
        options: Vec<(String, What, bool, Canvas)>,
    ) -> f32 {
        let width = (room - (columns - 1) as f32 * GAP) / columns as f32;
        let rows = options.len().div_ceil(columns);
        for (i, (name, what, is_chosen, picture)) in options.into_iter().enumerate() {
            let place = Place {
                x: left + (i % columns) as f32 * (width + GAP),
                y: top + (i / columns) as f32 * (high + GAP),
                width,
                height: high,
            };
            all.put(place, Show::Card(picture, self.block(2.0), name), what, is_chosen);
        }
        top + rows as f32 * (high + GAP)
    }

    /// How many blocks the picture of such a card has.
    fn card_blocks(&self, room: f32, columns: usize, high: f32) -> (i32, i32) {
        self.blocks((room - (columns - 1) as f32 * GAP) / columns as f32, high - CARD_NAME, 2.0)
    }

    fn start_page(&self, all: &mut List) {
        const HIGH: f32 = 78.0;
        let (width, height) = self.card_blocks(ROOM, 6, HIGH);
        all.title(LEFT, TOP, "Start from one of these, then change what you like");
        let button = Place { x: LEFT + ROOM - 124.0, y: TOP - 5.0, width: 124.0, height: 26.0 };
        all.put(button, Show::Button("Surprise me".into()), What::Surprise, false);
        let starters = STARTERS.iter().enumerate().map(|(i, start)| {
            let design = Design::from(start);
            (start.name.into(), What::Starter(i), self.design == design, design.postcard(width, height))
        });
        let below = self.cards(all, (LEFT, TOP + TITLE + 4.0, ROOM), (6, HIGH), starters.collect());
        if self.own.is_empty() {
            let place = Place { x: LEFT, y: below + 6.0, width: ROOM, height: 44.0 };
            let words =
                "Your dock changes along with the picture above. All you make is kept by itself, and your other \
                         scenes stay as they are. An AI chat can make one for you too, see Ask AI.";
            return all.show(place, Show::Words(words.into()));
        }
        all.title(LEFT, below + 4.0, "Your scenes");
        let own = self.own.iter().take(MOST_SHOWN).map(|(id, design)| {
            let is_open = self.id.as_ref() == Some(id);
            let design = if is_open { &self.design } else { design };
            (design.name.clone(), What::Own(id.clone()), is_open, design.postcard(width, height))
        });
        self.cards(all, (LEFT, below + 4.0 + TITLE, ROOM), (6, HIGH), own.collect());
    }

    fn ask_page(&self, all: &mut List) {
        let step = |all: &mut List, y: f32, title: &str, words: &str| {
            all.title(LEFT, y, title);
            let place = Place { x: LEFT, y: y + TITLE, width: ROOM, height: 34.0 };
            all.show(place, Show::Words(words.into()));
        };
        all.title(LEFT, TOP, "1. Say what you would like");
        all.put(
            Place { x: LEFT, y: TOP + TITLE + 2.0, width: ROOM, height: 82.0 },
            Show::Field(Field::Wish, "Such as: a cozy library at night with a sleepy owl, candles and falling leaves"),
            What::Type(Field::Wish),
            false,
        );
        let button = |y: f32| Place { x: LEFT, y, width: 168.0, height: 34.0 };
        all.put(button(TOP + 116.0), Show::MainButton("Copy the request".into()), What::CopyRequest, false);
        step(
            all,
            TOP + 168.0,
            "2. Paste it in an AI chat",
            "Any chat will do, also a free one. The request explains everything about scenes, and holds the one you see above \
             as an example. Then copy the whole answer.",
        );
        step(all, TOP + 244.0, "3. Bring the answer back", "You get a new scene, and can change everything about it.");
        all.put(button(TOP + 292.0), Show::MainButton("Paste the answer".into()), What::Paste, false);
    }

    fn colors_page(&self, all: &mut List) {
        const HIGH: f32 = 31.0;
        all.title(LEFT, TOP, "Click a color to change it");
        for (i, (_, _, group, name)) in SLOTS.iter().enumerate() {
            let place = Place {
                x: LEFT + (i / 7) as f32 * 184.0,
                y: TOP + TITLE + (i % 7) as f32 * HIGH,
                width: 176.0,
                height: HIGH - 3.0,
            };
            let name = format!("{group}: {}", name.to_lowercase());
            all.put(place, Show::Swatch(self.design.colors[i], name), What::Slot(i), self.slot == i);
        }
        let (left, width) = (LEFT + 384.0, ROOM - 384.0);
        let [hue, strong, light] = self.shade;
        let square = Place { x: left, y: TOP + 4.0, width, height: 150.0 };
        const ACROSS: i32 = 45;
        const DOWN: i32 = 25;
        let mut shades = Canvas::new(ACROSS, DOWN);
        for y in 0..DOWN {
            for x in 0..ACROSS {
                let color = color_of([hue, x as f32 / (ACROSS - 1) as f32, 1.0 - y as f32 / (DOWN - 1) as f32]);
                shades.fill_color(x, y, color, 1, 1);
            }
        }
        mark(&mut shades, strong * (ACROSS - 1) as f32, (1.0 - light) * (DOWN - 1) as f32);
        all.put(square, Show::Filled(shades), What::Shade, false);
        let mut hues = Canvas::new(ACROSS, 3);
        (0..ACROSS).for_each(|x| hues.fill_color(x, 0, color_of([x as f32 / ACROSS as f32 * 360.0, 0.8, 1.0]), 1, 3));
        let at = (hue / 360.0 * ACROSS as f32) as i32;
        hues.fill_color(at, 0, 0xFFFFFFFF, 1, 3);
        let strip = Place { y: square.y + square.height + 10.0, height: 18.0, ..square };
        all.put(strip, Show::Filled(hues), What::Hue, false);
        let digits = Place { y: strip.y + strip.height + 10.0, width: 110.0, height: 30.0, ..square };
        all.put(digits, Show::Field(Field::Digits, "#rrggbb"), What::Type(Field::Digits), false);

        let y = TOP + TITLE + 7.0 * HIGH + 8.0;
        all.title(LEFT, y, "Or take ready colors");
        let (width, height) = self.card_blocks(ROOM, 6, 46.0);
        let ready = STARTERS.iter().enumerate().map(|(i, start)| {
            let (design, mut picture) = (Design::from(start), Canvas::new(width, height));
            for x in 0..width {
                let slot = (x * 14 / width) as usize;
                picture.fill_color(x, 0, design.colors[slot], 1, height);
            }
            (start.name.into(), What::Colors(i), design.colors == self.design.colors, picture)
        });
        let y = self.cards(all, (LEFT, y + TITLE, ROOM), (6, 46.0), ready.collect()) + 4.0;
        all.title(LEFT, y + 7.0, "Glass");
        for (i, tint) in Tint::ALL.into_iter().enumerate() {
            let place = Place { x: LEFT + 60.0 + i as f32 * 42.0, y, width: 34.0, height: 34.0 };
            all.put(place, Show::Spot(0xFF00_0000 | tint.rgb()), What::Glass(tint), self.design.glass == tint);
        }
    }

    fn land_page(&self, all: &mut List) {
        const HIGH: f32 = 70.0;
        const ROW: f32 = TITLE + HIGH + 4.0;
        let now = &self.design;
        let (width, height) = self.card_blocks(ROOM, 7, HIGH);
        let with = |change: &dyn Fn(&mut Design)| {
            let mut design = now.clone();
            change(&mut design);
            design
        };
        let empty = || Canvas::new(width, height);
        let grounds = Ground::ALL.iter().map(|ground| {
            let mut on = empty();
            with(&|design| design.ground = *ground).land(&mut on, (1, width - 1), height - 3, 1.0);
            (ground.name().into(), What::Ground(*ground), now.ground == *ground, on)
        });
        let hangings = Hanging::ALL.iter().map(|hanging| {
            let mut on = empty();
            on.fill_color(0, 0, 0x40FFFFFF, width, 4);
            with(&|design| design.hanging = *hanging).hang(&mut on, (0, width), 3, 1.0, 1.0);
            (hanging.name().into(), What::Hanging(*hanging), now.hanging == *hanging, on)
        });
        let airs = Air::ALL.iter().map(|air| {
            let mut on = empty();
            for (x, y, color) in with(&|design| design.air = *air).air_dots((width, height, height), 14, 37) {
                on.fill_color(x, y, color, 1, 1);
            }
            (air.name().into(), What::Air(*air), now.air == *air, on)
        });
        let alt_tabs = AltTab::ALL.iter().map(|alt_tab| {
            let design = with(&|design| design.alt_tab = *alt_tab);
            (alt_tab.name().into(), What::AltTab(*alt_tab), now.alt_tab == *alt_tab, windows_in(&design, width, height))
        });
        let rows: [(&str, Vec<_>); 4] = [
            ("The land", grounds.collect()),
            ("What hangs from a dock at the top, and from the status bar", hangings.collect()),
            ("What moves in the air", airs.collect()),
            ("Your windows in Alt+Tab", alt_tabs.collect()),
        ];
        for (i, (title, options)) in rows.into_iter().enumerate() {
            let y = TOP + i as f32 * ROW - 4.0;
            all.title(LEFT, y, title);
            self.cards(all, (LEFT, y + TITLE - 2.0, ROOM), (7, HIGH), options);
        }
    }

    fn draw_page(&self, all: &mut List) {
        for (i, part) in Part::ALL.iter().enumerate() {
            let place = Place { x: LEFT + i as f32 * 102.0, y: TOP, width: 96.0, height: 30.0 };
            all.put(place, Show::Button(part.name().into()), What::Part(*part), self.part == *part);
        }
        let (columns, rows) = self.part.size();
        let cell = (300.0 / columns.max(rows) as f32).floor();
        let grid = Place { x: LEFT, y: TOP + 40.0, width: cell * columns as f32, height: cell * rows as f32 };
        all.put(grid, Show::Grid, What::Grid, false);
        for (i, (letter, ..)) in SLOTS.iter().enumerate() {
            let place = Place {
                x: LEFT + 314.0 + (i % 2) as f32 * 38.0,
                y: TOP + 40.0 + (i / 2) as f32 * 36.0,
                width: 32.0,
                height: 30.0,
            };
            let is_chosen = self.ink == *letter && self.tool != Tool::Eraser;
            all.put(place, Show::Ink(self.design.colors[i]), What::Ink(*letter), is_chosen);
        }
        let tools = [
            ("Pencil", What::Tool(Tool::Pencil), self.tool == Tool::Pencil),
            ("Eraser", What::Tool(Tool::Eraser), self.tool == Tool::Eraser),
            ("Fill", What::Tool(Tool::Fill), self.tool == Tool::Fill),
            ("Mirror", What::Mirror, self.mirrors),
            ("Clear", What::Clear, false),
        ];
        for (i, (name, what, is_chosen)) in tools.into_iter().enumerate() {
            let place = Place { x: LEFT + i as f32 * 78.0, y: TOP + 354.0, width: 72.0, height: 30.0 };
            all.put(place, Show::Button(name.into()), what, is_chosen);
        }
        const HIGH: f32 = 76.0;
        let (left, room) = (LEFT + 412.0, ROOM - 412.0);
        all.title(left, TOP + 7.0, "Or take a ready one");
        let (width, height) = self.card_blocks(room, 3, HIGH);
        let ready = STARTERS.iter().enumerate().map(|(i, start)| {
            let (from, mut on) = (Design::from(start), Canvas::new(width, height));
            let drawing = trimmed(from.drawing(self.part));
            let x = (width - drawing.first().map_or(0, Vec::len) as i32) / 2;
            stamp(&mut on, &self.design, &drawing, x, height - 3, 1.0);
            let is_chosen = from.drawing(self.part) == self.design.drawing(self.part);
            (DRAWINGS[self.part as usize][i].into(), What::Drawing(i), is_chosen, on)
        });
        let y = self.cards(all, (left, TOP + 40.0, room), (3, HIGH), ready.collect());
        if self.part != Part::Friend {
            return;
        }
        all.title(left, y + 6.0, "When the battery runs low");
        let low = LowBattery::ALL.iter().map(|low| {
            let (mut design, mut on) = (self.design.clone(), Canvas::new(width, height));
            design.low_battery = *low;
            design.battery(&mut on, (width - 18) / 2, height - 4, 0.45, false, 0);
            (low.name().into(), What::LowBattery(*low), self.design.low_battery == *low, on)
        });
        self.cards(all, (left, y + 6.0 + TITLE, room), (3, 62.0), low.collect());
    }

    fn share_page(&self, all: &mut List) {
        let words = |all: &mut List, y: f32, words: &str| {
            let place = Place { x: LEFT, y, width: ROOM, height: 34.0 };
            all.show(place, Show::Words(words.into()));
        };
        let button = |x: f32, y: f32| Place { x: LEFT + x, y, width: 190.0, height: 34.0 };
        all.title(LEFT, TOP, "Give this scene to somebody");
        words(
            all,
            TOP + TITLE,
            "A scene is a short text with colors, choices and three small drawings, and nothing else.",
        );
        all.put(button(0.0, TOP + 48.0), Show::MainButton("Copy as text".into()), What::Copy, false);
        if self.id.is_some() {
            all.put(button(200.0, TOP + 48.0), Show::Button("Show the file".into()), What::ShowFile, false);
        }
        all.title(LEFT, TOP + 110.0, "Get a scene from somebody");
        words(
            all,
            TOP + 110.0 + TITLE,
            "Copy the text they sent you, then click here. It is checked first, and it can't run anything on your PC.",
        );
        all.put(button(0.0, TOP + 158.0), Show::Button("Paste a scene".into()), What::Paste, false);
        if self.id.is_some() {
            all.title(LEFT, TOP + 220.0, "Remove this scene");
            words(all, TOP + 220.0 + TITLE, "Only this one goes. The dock then wears one of its own scenes.");
            let name = if self.asks_to_delete { "Yes, delete it for good" } else { "Delete this scene" };
            all.put(button(0.0, TOP + 268.0), Show::Button(name.into()), What::Delete, self.asks_to_delete);
        }
    }

    /// The scene on a dock, below a bar and in a panel.
    fn preview(&self) -> Canvas {
        const DOCK: (i32, i32) = (130, 21);
        const PANEL: (i32, i32) = (71, 36);
        let theme = Theme::Own(Arc::new(self.design.clone()));
        let (width, height) = self.blocks(PREVIEW.width, PREVIEW.height, 2.0);
        let mut on = Canvas::new(width, height);
        for y in 0..height {
            // Evening, in a few broad stripes.
            let color = [0xFF25305C, 0xFF2D3A6B, 0xFF37477B, 0xFF43558A][(y * 4 / height.max(1)) as usize];
            on.fill_color(0, y, color, width, 1);
        }
        let mut scene = Scene::new(theme.clone(), DockEdge::Bottom, DOCK.0, DOCK.1);
        for _ in 0..40 {
            scene.particles(false, true);
        }
        let (scene_width, dock_x, dock_y) = (scene.width(), scene.dock_x, scene.dock_y);
        let (left, top) = ((width - PANEL.0 - 14 - DOCK.0) / 2, height - DOCK.1 - 5);
        self.glass(&mut on, (left, top), DOCK);
        for i in 0..7 {
            let color =
                [0xFFF2F2F5, 0xFF6CC24A, 0xFF5AA9E6, 0xFFF4C542, 0xFFE8734A, 0xFFB58BE8, 0xFFF2F2F5][i as usize];
            on.fill_color(left + 13 + i * 16, top + 6, color, 9, 9);
        }
        copy(&mut on, scene.draw(1.0, true, false), scene_width, (left - dock_x, top - dock_y));
        let panel = (width - PANEL.0 - 7, height - PANEL.1 - 4);
        self.glass(&mut on, panel, PANEL);
        let mut inside = Canvas::new(63, 28);
        status_art::battery_scene(&mut inside, &theme, 0.7, false, 14.0, 40);
        copy(&mut on, &inside.pixels, 63, (panel.0 + 4, panel.1 + 4));
        self.glass(&mut on, (panel.0, 0), (PANEL.0, 7));
        self.design.hang(&mut on, (panel.0, panel.0 + PANEL.0), 6, 1.0, 1.0);
        on
    }

    fn glass(&self, on: &mut Canvas, (left, top): (i32, i32), (width, height): (i32, i32)) {
        let color = 0xB800_0000 | self.design.glass.rgb();
        on.blend(left + 1, top, color, width - 2, 1);
        on.blend(left, top + 1, color, width, height - 2);
        on.blend(left + 1, top + height - 1, color, width - 2, 1);
        for y in [top, top + height - 1] {
            on.blend(left + 1, y, 0x50FFFFFF, width - 2, 1);
        }
        for x in [left, left + width - 1] {
            on.blend(x, top + 1, 0x50FFFFFF, 1, height - 2);
        }
    }
}

/// The part of a card's height that its name takes.
pub const CARD_NAME: f32 = 20.0;

struct List(Vec<Item>);

impl List {
    fn put(&mut self, place: Place, show: Show, what: What, is_chosen: bool) {
        self.0.push(Item { place, show, what: Some(what), is_chosen, is_off: false });
    }

    fn show(&mut self, place: Place, show: Show) {
        self.0.push(Item { place, show, what: None, is_chosen: false, is_off: false });
    }

    fn title(&mut self, x: f32, y: f32, text: &str) {
        self.show(Place { x, y, width: LEFT + ROOM - x, height: 16.0 }, Show::Title(text.into()));
    }
}

/// Puts one picture on another.
fn copy(on: &mut Canvas, pixels: &[u32], width: i32, (left, top): (i32, i32)) {
    for (i, pixel) in (0..).zip(pixels) {
        on.blend(left + i % width, top + i / width, *pixel, 1, 1);
    }
}

/// A ring that can be seen on any color.
fn mark(on: &mut Canvas, x: f32, y: f32) {
    let (x, y) = (x.round() as i32, y.round() as i32);
    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        on.fill_color(x + dx, y + dy, 0xFFFFFFFF, 1, 1);
        on.fill_color(x + dx + dy, y + dy - dx, 0xFF000000, 1, 1);
    }
}

/// Three open windows as the switcher shows them in this scene.
fn windows_in(design: &Design, width: i32, height: i32) -> Canvas {
    let mut on = Canvas::new(width, height);
    let window = |on: &mut Canvas, x: i32, y: i32| {
        design.ink(on, x, y, b'w', 11, 9);
        design.ink(on, x + 1, y + 1, b'k', 9, 2);
        on.fill_color(x + 1, y + 3, 0xFFC9CBE0, 9, 5);
    };
    let third = width / 3;
    let spots = [0, 1, 2].map(|i| (third * i + (third - 11) / 2, [5, 2, 6][i as usize]));
    match design.alt_tab {
        AltTab::Posts => {
            design.land(&mut on, (0, width), height - 1, 1.0);
            for (x, y) in spots {
                design.ink(&mut on, x + 5, y + 8, b'6', 2, height - y - 11);
                window(&mut on, x, y);
            }
        }
        AltTab::Train => {
            design.ink(&mut on, 0, height - 3, b'k', width, 1);
            for (i, (x, _)) in spots.into_iter().enumerate() {
                design.ink(&mut on, x - 1, 5, b"579"[i], 13, height - 10);
                design.ink(&mut on, x - 1, 4, b'w', 13, 1);
                window(&mut on, x, 6);
                design.ink(&mut on, x + 1, height - 5, b'k', 3, 2);
                design.ink(&mut on, x + 7, height - 5, b'k', 3, 2);
            }
        }
        AltTab::Branch => {
            design.ink(&mut on, 0, 1, b'6', width, 2);
            for (x, y) in spots {
                design.ink(&mut on, x - 3, 0, b'f', 4, 4);
                design.ink(&mut on, x + 2, 3, b'9', 1, y + 3);
                design.ink(&mut on, x + 8, 3, b'9', 1, y + 3);
                window(&mut on, x, y + 5);
            }
        }
    }
    on
}

fn hex(color: u32) -> String {
    format!("#{:06x}", color & 0xFF_FFFF)
}

/// Hue from 0 to 360, strength and lightness from 0 to 1.
fn color_of([hue, strong, light]: [f32; 3]) -> u32 {
    let channel = |n: f32| {
        let k = (n + hue / 60.0) % 6.0;
        ((light - light * strong * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u32
    };
    0xFF00_0000 | channel(5.0) << 16 | channel(3.0) << 8 | channel(1.0)
}

fn shade_of(color: u32) -> [f32; 3] {
    let [red, green, blue] = [16, 8, 0].map(|by| (color >> by & 0xFF) as f32 / 255.0);
    let (most, least) = (red.max(green).max(blue), red.min(green).min(blue));
    let range = most - least;
    if range == 0.0 {
        return [0.0, 0.0, most];
    }
    let hue = if most == red {
        (green - blue) / range
    } else if most == green {
        2.0 + (blue - red) / range
    } else {
        4.0 + (red - green) / range
    };
    [(hue * 60.0).rem_euclid(360.0), range / most, most]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn maker() -> Maker {
        Maker::new(&Theme::from(SceneKind::Snow), vec![], 1.0)
    }

    fn click(maker: &mut Maker, what: What) -> Vec<Deed> {
        let place = maker.place_of(&what).unwrap_or_else(|| panic!("{what:?} is not on the page"));
        let done = maker.press(Some(what), (place.x + place.width / 2.0, place.y + place.height / 2.0));
        if done == [Deed::New] {
            maker.id = Some("scene-1".into());
        }
        done
    }

    #[test]
    fn every_page_fits_in_the_window() {
        let mut maker = maker();
        for scale in [1.0, 1.25, 1.5, 2.0] {
            maker.scale = scale;
            for with_own in [false, true] {
                if with_own {
                    maker.own = (0..30).map(|i| (i.to_string(), maker.design.clone())).collect();
                    maker.id = Some("3".into());
                }
                for (page, ..) in PAGES {
                    for part in Part::ALL {
                        (maker.page, maker.part) = (page, *part);
                        let items = maker.items();
                        let clicked: Vec<&Item> = items.iter().filter(|item| item.what.is_some()).collect();
                        for (i, item) in clicked.iter().enumerate() {
                            let place = item.place;
                            assert!(place.x >= 8.0 && place.x + place.width <= WIDTH - 12.0, "{:?}", item.what);
                            assert!(place.y + place.height <= HEIGHT - 36.0, "{:?} ends too low", item.what);
                            for other in &clicked[i + 1..] {
                                let apart = place.x + place.width <= other.place.x
                                    || other.place.x + other.place.width <= place.x
                                    || place.y + place.height <= other.place.y
                                    || other.place.y + other.place.height <= place.y;
                                assert!(apart, "{:?} is on {:?}", item.what, other.what);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_scene_is_made_at_the_first_change_and_kept_at_each_one() {
        let mut maker = maker();
        assert!(click(&mut maker, What::Page(Page::Land)).is_empty(), "looking around makes nothing");
        assert_eq!(click(&mut maker, What::Ground(Ground::Dunes)), [Deed::New]);
        assert_eq!(click(&mut maker, What::Ground(Ground::Dunes)), []);
        assert_eq!(click(&mut maker, What::Air(Air::Rain)), [Deed::Save]);
        assert_eq!(maker.design.name, "My scene");
        assert_eq!(click(&mut maker, What::Undo), [Deed::Save]);
        assert_eq!((maker.design.air, maker.design.ground), (Air::Snow, Ground::Dunes));
        assert_eq!(maker.key(VK_Y, false, true), [Deed::Save]);
        assert_eq!(maker.design.air, Air::Rain);
    }

    #[test]
    fn another_start_never_replaces_what_somebody_worked_on() {
        let mut maker = maker();
        assert_eq!(click(&mut maker, What::Starter(0)), [Deed::New]);
        assert_eq!(click(&mut maker, What::Starter(1)), [Deed::Save], "nothing was done to the first one");
        click(&mut maker, What::Page(Page::Colors));
        assert_eq!(click(&mut maker, What::Glass(Tint::Plum)), [Deed::Save]);
        click(&mut maker, What::Page(Page::Start));
        assert_eq!(click(&mut maker, What::Surprise), [Deed::New]);
        assert!(maker.key(VK_Z, false, true).is_empty(), "the steps of the other scene are not for this one");
    }

    #[test]
    fn draws_with_the_mouse_and_the_keyboard() {
        let mut maker = maker();
        click(&mut maker, What::Page(Page::Draw));
        click(&mut maker, What::Clear);
        assert!(maker.design.drawing(Part::Friend).concat().iter().all(|dot| *dot == b'.'));
        click(&mut maker, What::Ink(b'9'));
        click(&mut maker, What::Mirror);
        let grid = maker.place_of(&What::Grid).unwrap();
        let cell = grid.width / 14.0;
        let at = |x: f32, y: f32| (grid.x + (x + 0.5) * cell, grid.y + (y + 0.5) * cell);
        assert!(maker.press(Some(What::Grid), at(1.0, 2.0)).is_empty());
        maker.drag(at(5.0, 2.0));
        maker.drag(at(-40.0, 90.0));
        assert_eq!(maker.release(), [Deed::Save], "one stroke is one step");
        let row = String::from_utf8(maker.design.drawing(Part::Friend)[2].clone()).unwrap();
        assert_eq!(row, ".99999..99999.");
        maker.key(VK_Z, false, true);
        assert!(maker.design.drawing(Part::Friend).concat().iter().all(|dot| *dot == b'.'));

        click(&mut maker, What::Tool(Tool::Fill));
        maker.press(Some(What::Grid), at(3.0, 3.0));
        assert_eq!(maker.release(), [Deed::Save]);
        assert!(maker.design.drawing(Part::Friend).concat().iter().all(|dot| *dot == b'9'));
        click(&mut maker, What::Tool(Tool::Eraser));
        maker.focused = Some(What::Grid);
        maker.key(VK_RIGHT, false, false);
        assert_eq!(maker.key(VK_SPACE, false, false), [Deed::Save]);
        assert_eq!(maker.design.drawing(Part::Friend)[0][..3], *b"9.9");
    }

    #[test]
    fn mixes_colors() {
        for color in [0xFF000000, 0xFFFFFFFF, 0xFF12AB9F, 0xFFFF0001, 0xFF7A62CC, 0xFFFFC2D6] {
            assert_eq!(color_of(shade_of(color)), color, "{color:x}");
        }
        let mut maker = maker();
        click(&mut maker, What::Page(Page::Colors));
        click(&mut maker, What::Slot(8));
        click(&mut maker, What::Type(Field::Digits));
        maker.type_text("#000000");
        assert_eq!(maker.key(VK_RETURN, false, false), [Deed::New]);
        assert_eq!(maker.design.colors[8], 0xFF000000);
        maker.id = Some("scene-1".into());
        let place = maker.place_of(&What::Hue).unwrap();
        maker.press(Some(What::Hue), (place.x + place.width / 3.0, place.y));
        assert!(maker.release().is_empty(), "black stays black");
        let place = maker.place_of(&What::Shade).unwrap();
        maker.press(Some(What::Shade), (place.x, place.y));
        maker.drag((place.x + 2.0 * place.width, place.y - 40.0));
        assert_eq!(maker.release(), [Deed::Save]);
        assert_eq!(maker.design.colors[8] & 0xFFFF00, 0x00FF00, "the hue that was chosen for the black");
        click(&mut maker, What::Type(Field::Digits));
        maker.type_text("green");
        assert!(maker.key(VK_RETURN, false, false).is_empty());
    }

    #[test]
    fn gets_a_scene_from_an_ai_chat() {
        let mut maker = maker();
        click(&mut maker, What::Page(Page::Ask));
        click(&mut maker, What::Type(Field::Wish));
        maker.type_text("a library with an owl");
        let done = click(&mut maker, What::CopyRequest);
        let [Deed::Copy(request)] = &done[..] else { panic!("{done:?}") };
        assert!(request.contains("a library with an owl"));
        assert_eq!(click(&mut maker, What::Paste), [Deed::Paste]);
        assert!(maker.paste(request).is_empty());
        assert!(maker.message.contains("request itself"), "{}", maker.message);
        assert!(maker.paste("Sorry, I can't draw.").is_empty() && !maker.message.is_empty());
        let answer = Design::from(&STARTERS[2]).text().replace("Moon base", "Owl library");
        assert_eq!(maker.paste(&format!("Sure!\n```json\n{answer}\n```")), [Deed::New]);
        assert!(maker.message.contains("Owl library"));
        maker.id = Some("scene-1".into());
        click(&mut maker, What::Page(Page::Start));
        assert_eq!(click(&mut maker, What::Starter(0)), [Deed::New], "the answer stays");
    }

    #[test]
    fn asks_before_it_deletes() {
        let mut maker = maker();
        maker.go_on("scene-1".into(), Design::from(&STARTERS[1]));
        click(&mut maker, What::Page(Page::Share));
        assert!(click(&mut maker, What::Delete).is_empty());
        click(&mut maker, What::Copy);
        assert!(click(&mut maker, What::Delete).is_empty(), "something else came in between");
        assert_eq!(click(&mut maker, What::Delete), [Deed::Delete("scene-1".into())]);
    }

    #[test]
    fn names_a_scene() {
        let mut maker = maker();
        click(&mut maker, What::Type(Field::Name));
        maker.type_text("Owl\nlibrary");
        assert_eq!(click(&mut maker, What::Page(Page::Draw)), [Deed::New], "clicking elsewhere keeps the name");
        assert_eq!((maker.design.name.as_str(), maker.page), ("Owllibrary", Page::Draw));
        click(&mut maker, What::Type(Field::Name));
        maker.key(VK_DELETE, false, false);
        assert!(maker.key(VK_RETURN, false, false).is_empty());
        assert_eq!(maker.design.name, "Owllibrary");
    }

    #[test]
    fn surprises_are_whole_scenes() {
        let mut maker = maker();
        for _ in 0..50 {
            let design = maker.surprise();
            assert_eq!(Design::read(&design.text()), Ok(design));
        }
    }
}
