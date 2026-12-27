//! The window of the scene maker: it draws what `maker.rs` has on its pages, and passes on the mouse and the keyboard.
use crate::customize::{dialog, Dialog};
use crate::design::{Part, Theme, SLOTS};
use crate::graphics::{paint, Font, Graphics, Pen, Place, Text, LIGHT};
use crate::input;
use crate::maker::*;
use crate::readable::{self, on_screen, Role, Thing};
use crate::scene_files::Kept;
use windows::core::{w, Result, PCWSTR};
use windows::Foundation::Numerics::Vector2;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: PCWSTR = w!("Dockcraft Scene Maker");

const FAINT_TEXT: u32 = 0xC8F2F2F5;
const DARK: u32 = 0xFF1B1C1E; // On the highlight color.
const CARD: u32 = 0x1AFFFFFF;
const CARD_HOVERED: u32 = 0x2EFFFFFF;
const EDGE: u32 = 0x40FFFFFF;
const SHADE: u32 = 0x26000000;
const FOCUS: u32 = 0xFFFFFFFF;
/// Between the sides of a box and what is typed in it.
const INSET: f32 = 8.0;

pub struct MakerWindow {
    dialog: Dialog,
    graphics: Graphics,
    maker: Option<Maker>,
    items: Vec<Item>,
    hovered: Option<What>,
    scale: f32,
    /// The first half of a letter that comes in two.
    high: Option<u16>,
    /// A test has a clipboard of its own.
    test_clipboard: Option<String>,
}

impl MakerWindow {
    pub fn new(graphics: &Graphics, owner: HWND, procedure: WNDPROC, is_test: bool) -> Result<Self> {
        Ok(MakerWindow {
            dialog: dialog(graphics, owner, procedure, CLASS, w!("Scene maker"))?,
            graphics: graphics.clone(),
            maker: None,
            items: vec![],
            hovered: None,
            scale: 1.0,
            high: None,
            test_clipboard: is_test.then(String::new),
        })
    }

    pub fn window(&self) -> HWND {
        self.dialog.window
    }

    pub fn is_open(&self) -> bool {
        self.maker.is_some()
    }

    pub fn maker(&mut self) -> Option<&mut Maker> {
        self.maker.as_mut()
    }

    /// For a new scene that starts out like this one.
    pub fn open(&mut self, like: &Theme, own: Vec<Kept>, area: RECT, scale: f32) -> Result<()> {
        self.maker = Some(Maker::new(like, own, scale));
        self.show_in(area, scale)
    }

    /// Shows it in the middle of this part of the screen, smaller if there is not enough room.
    pub fn show_in(&mut self, area: RECT, scale: f32) -> Result<()> {
        let Some(maker) = &mut self.maker else { return Ok(()) };
        let (wide, high) = ((area.right - area.left) as f32, (area.bottom - area.top) as f32);
        self.scale = scale.min(wide / WIDTH).min(high / HEIGHT);
        maker.scale = self.scale;
        self.hovered = None;
        self.refresh()?;
        self.dialog.show(area, (WIDTH * self.scale, HEIGHT * self.scale))?;
        // Glass that is made before the window shows stays dull.
        self.refresh_glass()
    }

    pub fn close(&mut self) -> Result<()> {
        if self.maker.take().is_some() {
            self.items.clear();
            self.dialog.hide()?;
        }
        Ok(())
    }

    /// Shows the scene as it is now.
    pub fn refresh(&mut self) -> Result<()> {
        let Some(maker) = &self.maker else { return Ok(()) };
        self.items = maker.items();
        self.draw()
    }

    /// Also for a new glass color or other corners.
    pub fn refresh_glass(&mut self) -> Result<()> {
        if !self.is_open() {
            return Ok(());
        }
        let size = Vector2 { X: (WIDTH * self.scale).round(), Y: (HEIGHT * self.scale).round() };
        self.dialog.put_glass(&self.graphics, size, self.scale)?;
        self.draw()
    }

    /// The middle of something that can be clicked, in pixels from the corner.
    pub fn spot(&self, i: usize) -> Option<(i32, i32)> {
        let (x, y) = self.maker.as_ref()?.spot(i)?;
        Some(((x * self.scale) as i32, (y * self.scale) as i32))
    }

    // Input.

    /// What the dock has to do now. None if the message is nothing for the maker.
    pub fn handle(&mut self, message: u32, w: WPARAM, (x, y): (i32, i32)) -> Option<Result<Vec<Deed>>> {
        let at = (x as f32 / self.scale, y as f32 / self.scale);
        let is_test = self.test_clipboard.is_some();
        let maker = self.maker.as_mut()?;
        let over = || self.items.iter().find(|item| item.what.is_some() && item.place.contains(at.0, at.1));
        let deeds = match message {
            WM_MOUSEMOVE if maker.is_dragging() => {
                maker.drag(at);
                vec![]
            }
            WM_MOUSEMOVE | WM_MOUSELEAVE => {
                let hovered = over().filter(|_| message == WM_MOUSEMOVE).and_then(|item| item.what.clone());
                if hovered == self.hovered {
                    return Some(Ok(vec![]));
                }
                self.hovered = hovered;
                return Some(self.draw().map(|_| vec![]));
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let what = over().and_then(|item| item.what.clone());
                let deeds = maker.press(what.clone(), at);
                match what {
                    // Anywhere else, the window can be dragged. Posted, because Windows handles all of it in one go.
                    None => {
                        let _ = unsafe {
                            PostMessageW(self.dialog.window, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0))
                        };
                    }
                    Some(What::Type(field)) => {
                        if let Err(problem) = self.place_caret(field, at) {
                            return Some(Err(problem));
                        }
                    }
                    Some(_) if maker.is_dragging() && !is_test => {
                        unsafe { SetCapture(self.dialog.window) };
                    }
                    Some(_) => (),
                }
                deeds
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED if maker.is_dragging() => {
                let deeds = maker.release();
                if message == WM_LBUTTONUP && !is_test {
                    let _ = unsafe { ReleaseCapture() };
                }
                deeds
            }
            readable::USE => {
                let what = self.items.get(w.0).filter(|item| !item.is_off).and_then(|item| item.what.clone());
                let typed = maker.typing.as_ref().map(|typing| What::Type(typing.field));
                match what {
                    Some(what) if typed.as_ref() != Some(&what) => {
                        let mut deeds = maker.finish_typing(true);
                        deeds.extend(maker.choose(what));
                        deeds
                    }
                    _ => vec![],
                }
            }
            WM_KEYDOWN => {
                let is_down = |key: VIRTUAL_KEY| !is_test && unsafe { GetKeyState(key.0 as i32) } < 0;
                let control = is_down(VK_CONTROL) && !is_down(VK_MENU);
                maker.key(VIRTUAL_KEY(w.0 as u16), is_down(VK_SHIFT), control)
            }
            WM_CHAR => {
                let unit = w.0 as u16;
                let units: Vec<u16> = self.high.take().into_iter().chain([unit]).collect();
                if (0xD800..0xDC00).contains(&unit) {
                    self.high = Some(unit); // The other half of the letter comes next.
                    return Some(Ok(vec![]));
                }
                let text = String::from_utf16_lossy(&units);
                if text.chars().all(char::is_control) || maker.typing.is_none() {
                    return Some(Ok(vec![])); // Enter and the like come as keys too.
                }
                maker.type_text(&text);
                vec![]
            }
            WM_CLOSE => maker.finish_typing(true).into_iter().chain([Deed::Close]).collect(),
            _ => return None,
        };
        let deeds = self.use_clipboard(deeds);
        Some(self.refresh().map(|_| deeds))
    }

    fn use_clipboard(&mut self, deeds: Vec<Deed>) -> Vec<Deed> {
        let mut left = vec![];
        for deed in deeds {
            let Some(maker) = &mut self.maker else { return left };
            match deed {
                Deed::Copy(text) => match &mut self.test_clipboard {
                    Some(clipboard) => *clipboard = text,
                    None => input::set_clipboard_text(self.dialog.window, &text),
                },
                Deed::Paste => {
                    let text = match &self.test_clipboard {
                        Some(clipboard) => Some(clipboard.clone()),
                        None => input::clipboard_text(self.dialog.window),
                    };
                    let text = text.unwrap_or_default();
                    if maker.typing.is_some() {
                        maker.type_text(&text);
                    } else {
                        left.extend(maker.paste(&text));
                    }
                }
                deed => left.push(deed),
            }
        }
        left
    }

    fn lay(&self, field: Field, text: &str) -> Result<Text> {
        let place = self.items.iter().find(|item| item.what == Some(What::Type(field))).map(|item| item.place);
        let room = place.map_or(0.0, |place| (place.width - 2.0 * INSET) * self.scale);
        match field {
            Field::Wish => self.graphics.wrapped(text, Font::Text, 13.0 * self.scale, room),
            Field::Name => self.graphics.text(text, Font::Bold, 16.0 * self.scale, 100_000.0),
            Field::Digits => self.graphics.text(text, Font::Text, 13.0 * self.scale, 100_000.0),
        }
    }

    /// Where the first letter of a box starts, for text of this height.
    fn text_start(&self, field: Field, place: Place, text: &Text) -> (f32, f32) {
        let middle = (place.y + place.height / 2.0) * self.scale - text.height / 2.0;
        let y = if field == Field::Wish { (place.y + 7.0) * self.scale } else { middle };
        (((place.x + INSET) * self.scale).round(), y.round())
    }

    fn place_caret(&mut self, field: Field, at: (f32, f32)) -> Result<()> {
        let Some(place) = self.items.iter().find(|item| item.what == Some(What::Type(field))).map(|item| item.place)
        else {
            return Ok(());
        };
        let Some(text) = self.maker.as_ref().and_then(|maker| maker.typing.as_ref()).map(|typing| typing.text.text())
        else {
            return Ok(());
        };
        let laid = self.lay(field, &text)?;
        let (left, top) = self.text_start(field, place, &laid);
        let (x, y) = (at.0 * self.scale - left, at.1 * self.scale - top);
        let letter = if field == Field::Wish { laid.letter_at(&text, x, y)? } else { laid.nearest_letter(&text, x)? };
        if let Some(typing) = self.maker.as_mut().and_then(|maker| maker.typing.as_mut()) {
            // The first click in a box selects all of it, as long as nothing was typed.
            let all_selected = typing.text.selection() == (0, text.chars().count());
            if !all_selected || field == Field::Wish || self.hovered.is_none() {
                typing.text.move_to(letter, false);
            }
        }
        Ok(())
    }

    /// For screen readers: what is on the page, with a name for what only has a picture or a color.
    pub fn things(&self) -> Vec<Thing> {
        let Some(maker) = &self.maker else { return vec![] };
        let all = self.items.iter().enumerate().filter_map(|(i, item)| {
            let chosen = Role::Choice(item.is_chosen);
            let (name, role) = match (&item.show, &item.what) {
                (Show::Title(text) | Show::Words(text) | Show::Message(text), _) => (text.clone(), Role::Text),
                (Show::Page(_, name), _) => (name.to_string(), chosen),
                (Show::Button(name), Some(What::Mirror)) => (name.clone(), Role::Switch(item.is_chosen)),
                (Show::Button(name), Some(What::Tool(_) | What::Part(_))) => (name.clone(), chosen),
                (Show::Button(name) | Show::MainButton(name), _) => (name.clone(), Role::Button),
                (Show::Symbol(_), Some(what)) => (format!("{what:?}"), Role::Button), // Undo, Redo and Close.
                (Show::Card(_, _, name), what) => (format!("{}{name}", group_of(what.as_ref())), chosen),
                (Show::Picture(..), _) => ("The scene on a dock".into(), Role::Text),
                (Show::Filled(_), Some(What::Hue)) => ("Hue, arrow keys change it".into(), Role::Canvas),
                (Show::Filled(_), _) => {
                    let color = maker.text_of(Field::Digits);
                    (format!("Strength and lightness, arrow keys change them, now {color}"), Role::Canvas)
                }
                (Show::Swatch(_, name), _) => (name.clone(), chosen),
                (Show::Ink(_), Some(What::Ink(letter))) => (format!("Paint: {}", ink_name(*letter)), chosen),
                (Show::Spot(_), Some(What::Glass(tint))) => (format!("Glass: {tint:?}"), chosen),
                (Show::Field(field, _), _) => {
                    let name = match field {
                        Field::Name => "Name of the scene",
                        Field::Wish => "What you would like",
                        Field::Digits => "Color as six digits",
                    };
                    let typing = maker.typing.as_ref().filter(|typing| typing.field == *field);
                    let text = typing.map_or_else(|| maker.text_of(*field), |typing| typing.text.text());
                    (name.into(), Role::Field(text))
                }
                (Show::Grid, _) => {
                    let (x, y) = maker.cursor;
                    let letter = maker.design.drawing(maker.part).get(y).and_then(|row| row.get(x)).copied();
                    let color = letter.map_or("empty".into(), ink_name);
                    (format!("{} drawing, column {}, row {}, {color}", maker.part.name(), x + 1, y + 1), Role::Canvas)
                }
                _ => return None,
            };
            let typed = maker.typing.as_ref().map(|typing| What::Type(typing.field));
            let has_focus = item.what.is_some() && item.what == typed.or_else(|| maker.focused.clone());
            let place = on_screen(self.dialog.window, item.place.scaled(self.scale));
            (!name.is_empty()).then(|| Thing::new(i, name, role, place).off(item.is_off).focused(has_focus))
        });
        all.collect()
    }

    // Drawing.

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

    fn draw(&self) -> Result<()> {
        let Some(maker) = &self.maker else { return Ok(()) };
        let scale = self.scale;
        let style = self.graphics.style();
        let surface = self.graphics.surface((WIDTH * scale).round(), (HEIGHT * scale).round())?;
        paint(&surface, |pen| {
            // The side with the pages is a little darker, inside the glass's edge.
            let side = Place { x: 1.5, y: 1.5, width: SIDE - 1.5, height: HEIGHT - 3.0 };
            pen.fill_left(self.px(side), (style.radius - 1.5) * scale, SHADE)?;
            self.put(pen, &self.write("Scene maker", Font::Bold, 16.0, SIDE)?, 22.0, 31.0, LIGHT)?;
            for item in &self.items {
                self.draw_item(pen, maker, item)?;
            }
            let focused = maker.focused.as_ref().filter(|_| maker.typing.is_none());
            if let Some(item) = self.items.iter().find(|item| item.what.is_some() && item.what.as_ref() == focused) {
                let Place { x, y, width, height } = item.place;
                let place = Place { x: x - 2.5, y: y - 2.5, width: width + 5.0, height: height + 5.0 };
                pen.outline(self.px(place), 9.0 * scale, (1.5 * scale).round(), FOCUS)?;
            }
            Ok(())
        })?;
        self.dialog.content.SetBrush(&self.graphics.compositor.CreateSurfaceBrushWithSurface(&surface)?)
    }

    fn draw_item(&self, pen: &Pen, maker: &Maker, item: &Item) -> Result<()> {
        let (scale, place) = (self.scale, item.place);
        let accent = self.graphics.style().accent;
        let is_hovered = item.what.is_some() && item.what == self.hovered && !item.is_off;
        let (radius, middle) = (8.0 * scale, place.y + place.height / 2.0);
        let back = if is_hovered { CARD_HOVERED } else { CARD };
        // A thick bright edge around what is chosen.
        let outline = |pen: &Pen, radius: f32| {
            let (thick, color) =
                if item.is_chosen { ((2.0 * scale).round(), accent) } else { (scale.round().max(1.0), EDGE) };
            pen.outline(self.px(place), radius, thick, color)
        };
        match &item.show {
            Show::Title(text) => {
                self.put(pen, &self.write(text, Font::Bold, 13.0, place.width)?, place.x, middle, LIGHT)
            }
            Show::Words(text) => {
                let text = self.graphics.wrapped(text, Font::Text, 12.0 * scale, place.width * scale)?;
                pen.text(&text, (place.x * scale).round(), (place.y * scale).round(), FAINT_TEXT)
            }
            Show::Message(text) => {
                self.put(pen, &self.write(text, Font::Bold, 13.0, place.width)?, place.x, middle, accent)
            }
            Show::Page(symbol, name) => {
                if item.is_chosen || is_hovered {
                    pen.fill(self.px(place), radius, back)?;
                }
                if item.is_chosen {
                    let mark = Place { y: place.y + 10.0, width: 3.0, height: 16.0, ..place };
                    pen.fill(self.px(mark), 1.5 * scale, accent)?;
                }
                self.put(pen, &self.write(symbol, Font::Symbols, 14.0, 40.0)?, place.x + 12.0, middle, LIGHT)?;
                let name = self.write(name, Font::Text, 13.0, place.width - 40.0)?;
                self.put(pen, &name, place.x + 36.0, middle, LIGHT)
            }
            Show::MainButton(name) => {
                pen.fill(self.px(place), radius, if is_hovered { LIGHT } else { accent })?;
                self.center(pen, &self.write(name, Font::Bold, 13.0, place.width)?, place, DARK)
            }
            Show::Button(name) => {
                pen.fill(self.px(place), radius, back)?;
                let font = if item.is_chosen { Font::Bold } else { Font::Text };
                self.center(pen, &self.write(name, font, 12.0, place.width - 6.0)?, place, LIGHT)?;
                outline(pen, radius)
            }
            Show::Symbol(symbol) => {
                if is_hovered {
                    pen.fill(self.px(place), radius, CARD_HOVERED)?;
                }
                let color = if item.is_off { 0x50F2F2F5 } else { LIGHT };
                self.center(pen, &self.write(symbol, Font::Symbols, 14.0, 40.0)?, place, color)
            }
            Show::Card(picture, block, name) => {
                pen.fill(self.px(place), radius, back)?;
                let seen = self.px(Place { height: place.height - CARD_NAME, ..place });
                let all = Place { width: picture.width as f32 * block, height: picture.height as f32 * block, ..seen };
                pen.inside(self.px(place), |pen| {
                    pen.clipped(seen, |pen| {
                        pen.picture(&picture.premultiplied(), picture.width, picture.height, all, true)
                    })
                })?;
                let font = if item.is_chosen { Font::Bold } else { Font::Text };
                let label = Place { y: place.y + place.height - CARD_NAME, height: CARD_NAME - 1.0, ..place };
                self.center(pen, &self.write(name, font, 11.5, place.width - 8.0)?, label, LIGHT)?;
                outline(pen, radius)
            }
            Show::Picture(picture, block) => {
                let place = self.px(place);
                let all = Place { width: picture.width as f32 * block, height: picture.height as f32 * block, ..place };
                pen.inside(place, |pen| pen.picture(&picture.premultiplied(), picture.width, picture.height, all, true))
            }
            Show::Filled(picture) => {
                let pixels = picture.premultiplied();
                pen.picture(&pixels, picture.width, picture.height, self.px(place), true)?;
                pen.outline(self.px(place), 0.0, scale.round().max(1.0), EDGE)
            }
            Show::Swatch(color, name) => {
                if item.is_chosen || is_hovered {
                    pen.fill(self.px(place), 6.0 * scale, back)?;
                }
                let spot = Place { x: place.x + 3.0, y: place.y + 3.0, width: 32.0, height: place.height - 6.0 };
                pen.fill(self.px(spot), 4.0 * scale, *color)?;
                pen.outline(self.px(spot), 4.0 * scale, scale.round().max(1.0), 0x80FFFFFF)?;
                let font = if item.is_chosen { Font::Bold } else { Font::Text };
                self.put(pen, &self.write(name, font, 12.0, place.width - 46.0)?, place.x + 43.0, middle, LIGHT)?;
                if item.is_chosen {
                    outline(pen, 6.0 * scale)?;
                }
                Ok(())
            }
            Show::Ink(color) => {
                pen.fill(self.px(place), 6.0 * scale, *color)?;
                if item.is_chosen {
                    let around = Place {
                        x: place.x - 3.0,
                        y: place.y - 3.0,
                        width: place.width + 6.0,
                        height: place.height + 6.0,
                    };
                    return pen.outline(self.px(around), 8.0 * scale, (2.0 * scale).round(), LIGHT);
                }
                pen.outline(
                    self.px(place),
                    6.0 * scale,
                    scale.round().max(1.0),
                    if is_hovered { LIGHT } else { 0x80FFFFFF },
                )
            }
            Show::Spot(color) => {
                let center = ((place.x + place.width / 2.0) * scale, middle * scale);
                if item.is_chosen || is_hovered {
                    pen.circle(center, 16.5 * scale, if item.is_chosen { LIGHT } else { 0x60FFFFFF })?;
                }
                pen.circle(center, 14.0 * scale, 0xFF77777A)?; // So that dark ones stand out.
                pen.circle(center, 13.0 * scale, *color)
            }
            Show::Field(field, hint) => self.draw_field(pen, maker, item, *field, hint),
            Show::Grid => self.draw_grid(pen, maker, place),
        }
    }

    fn draw_field(&self, pen: &Pen, maker: &Maker, item: &Item, field: Field, hint: &str) -> Result<()> {
        let (scale, place) = (self.scale, item.place);
        let typing = maker.typing.as_ref().filter(|typing| typing.field == field);
        let is_hovered = item.what == self.hovered;
        pen.fill(self.px(place), 6.0 * scale, if typing.is_some() { 0x40000000 } else { 0x26000000 })?;
        let edge = if is_hovered { 0x90FFFFFF } else { EDGE };
        let edge = if typing.is_some() { self.graphics.style().accent } else { edge };
        pen.outline(self.px(place), 6.0 * scale, scale.round().max(1.0), edge)?;
        let text = typing.map_or_else(|| maker.text_of(field), |typing| typing.text.text());
        if text.is_empty() {
            let shown = self.lay(field, hint)?;
            let (x, y) = self.text_start(field, place, &shown);
            pen.text(&shown, x, y, 0x90F2F2F5)?;
        }
        let laid = self.lay(field, &text)?;
        let (mut x, mut y) = self.text_start(field, place, &laid);
        let inside = self.px(Place { x: place.x + INSET - 2.0, width: place.width - 2.0 * INSET + 4.0, ..place });
        let caret = typing.map(|typing| laid.letter_place(&text, typing.text.caret)).transpose()?;
        if let Some(caret) = caret {
            // The caret stays in sight when there is more text than room.
            x -= (caret.x - inside.width + 6.0 * scale).max(0.0);
            y -= (y + caret.y + caret.height - inside.y - inside.height + 4.0 * scale).max(0.0);
        }
        pen.clipped(inside, |pen| {
            let selection = typing.map_or((0, 0), |typing| typing.text.selection());
            for letter in selection.0..selection.1 {
                let letter = laid.letter_place(&text, letter)?;
                pen.fill(Place { x: x + letter.x, y: y + letter.y, ..letter }, 0.0, 0x804F93C4)?;
            }
            pen.text(&laid, x, y, LIGHT)?;
            caret.map_or(Ok(()), |caret| {
                let width = (1.5 * scale).round();
                pen.fill(Place { x: (x + caret.x).round(), y: y + caret.y, width, height: caret.height }, 0.0, LIGHT)
            })
        })
    }

    fn draw_grid(&self, pen: &Pen, maker: &Maker, place: Place) -> Result<()> {
        let drawing = maker.design.drawing(maker.part);
        let (columns, rows) = Part::size(maker.part);
        let cell = place.width / columns as f32;
        let at = |x: usize, y: usize| {
            self.px(Place { x: place.x + x as f32 * cell, y: place.y + y as f32 * cell, width: cell, height: cell })
        };
        for (y, row) in drawing.iter().enumerate() {
            for (x, letter) in row.iter().enumerate() {
                let empty = if (x + y) % 2 == 0 { 0x1CFFFFFF } else { 0x10FFFFFF };
                pen.fill(at(x, y), 0.0, if *letter == b'.' { empty } else { maker.design.color(*letter) })?;
            }
        }
        let thin = self.scale.round().max(1.0);
        if maker.mirrors {
            let middle = Place { x: place.x + place.width / 2.0 - 0.5, width: 1.0, ..place };
            pen.fill(self.px(middle), 0.0, 0xB0FFFFFF)?;
        }
        pen.outline(self.px(place), 0.0, thin, EDGE)?;
        if maker.focused == Some(What::Grid) {
            let (x, y) = maker.cursor;
            if x < columns && y < rows {
                pen.outline(at(x, y), 0.0, 2.0 * thin, FOCUS)?;
            }
        }
        Ok(())
    }
}

/// What a card is about, for people who don't see where it lies.
fn group_of(what: Option<&What>) -> &'static str {
    match what {
        Some(What::Own(_)) => "Your scene: ",
        Some(What::Colors(_)) => "Colors: ",
        Some(What::Ground(_)) => "Land: ",
        Some(What::Hanging(_)) => "Hanging: ",
        Some(What::Air(_)) => "Air: ",
        Some(What::AltTab(_)) => "Alt+Tab: ",
        Some(What::LowBattery(_)) => "Low battery: ",
        _ => "",
    }
}

/// What the color of this letter is for. A dot is no color.
fn ink_name(letter: u8) -> String {
    let slot = SLOTS.iter().find(|(known, ..)| *known == letter);
    slot.map_or("empty".into(), |(_, _, group, name)| format!("{group}, {}", name.to_lowercase()))
}
