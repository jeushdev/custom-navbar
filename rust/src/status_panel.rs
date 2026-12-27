//! The battery and quick settings that open from the status bar, in place of the ones from Windows.
use crate::canvas::Canvas;
use crate::card::{Card, Frame};
use crate::design::Theme;
use crate::flyouts::Flyout;
use crate::graphics::{Font, Graphics, Pen, Place, Text, LIGHT};
use crate::languages;
use crate::layout::{BORDER, GAP_TO_EDGE};
use crate::quick_settings::{Ask, Radios};
use crate::readable::{on_screen, Role, Thing};
use crate::scene::SceneKind;
use crate::settings::{BarSpot, Settings};
use crate::status::Battery;
use crate::status_art as art;
use crate::status_bar::describe;
use crate::view::{Facts, HOVERED};
use crate::watch;
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub const CLASS: PCWSTR = w!("Dockcraft quick settings");
const GAP_TO_BAR: f32 = 10.0;
const PADDING: f32 = 11.0;
const PICTURE_ROWS: i32 = 28;
const SLIDER_ROWS: i32 = 10;
const ON_SHELF: usize = 5;
const MUTED: u32 = 0xFFC9C9D2;
const OFF: u32 = 0x80F2F2F5;
const FOCUS: u32 = 0xB0FFFFFF;

/// Something the panel can open. It is shown as a picture, and its name is told in words.
struct Link {
    name: &'static str,
    picture: art::Sprite,
    deed: Deed,
}

/// Windows has no official switch for battery saver, night light and do not disturb, so they open the page in its Settings.
fn links(has_languages: bool) -> Vec<Link> {
    let link = |name, picture, deed| Link { name, picture, deed };
    let mut links = vec![
        link("Wi-Fi networks", art::WIFI, Deed::Open(Flyout::WiFi)),
        link("Bluetooth", art::BLUETOOTH, Deed::Open(Flyout::Bluetooth)),
        link("USB", art::USB, Deed::Choose(List::Devices)),
        link("Sound output", art::HEADPHONES, Deed::Open(Flyout::Sound)),
        link("Cast", art::CAST, Deed::Open(Flyout::Cast)),
        link("Language", art::LANGUAGE, Deed::Choose(List::Languages)),
        link("Battery saver", art::BATTERY_SAVER, Deed::OpenPage("batterysaver")),
        link("Night light", art::LAMP, Deed::OpenPage("nightlight")),
        link("Quick settings", art::SLIDERS, Deed::Open(Flyout::QuickSettings)),
        link("Do not disturb", art::MOON, Deed::OpenPage("notifications")),
    ];
    if !has_languages {
        links.retain(|link| link.name != "Language");
    }
    links
}

/// What opens as a menu from the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum List {
    Devices,
    Languages,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Control {
    WiFi,
    Bluetooth,
    Volume,
    Brightness,
    Link(usize),
}

/// What the dock should do after a click or a key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Deed {
    Ask(Ask),
    Open(Flyout),
    Choose(List),
    OpenPage(&'static str),
    Dismiss,
}

struct Label {
    text: Text,
    x: f32,
    y: f32,
    color: u32,
}

#[derive(Clone)]
struct Sizes {
    scene: Theme,
    big: bool,
    scale: f32,
    cell: i32,
    columns: i32,
    font: f32,
}

pub struct StatusPanel {
    graphics: Graphics,
    pub card: Card,
    sizes: Option<Sizes>,
    picture: Option<Place>,
    labels: Vec<Label>,
    controls: Vec<(Control, Place)>,
    links: Vec<Link>,
    shelves: Vec<Place>,
    heading: (f32, f32), // Of the shelves. It names what the mouse or the keyboard is on.
    facts: Facts,
    radios: Radios,
    waits: bool, // For Windows to switch a radio.
    volume: f64,
    brightness: Option<f64>,
    hovered: Option<Control>,
    held: Option<Control>,
    focused: Option<usize>, // Only once the keyboard is used.
    tick: i32,
}

impl StatusPanel {
    pub fn new(graphics: &Graphics) -> Result<Self> {
        Ok(StatusPanel {
            graphics: graphics.clone(),
            card: Card::new(graphics, CLASS, true)?,
            sizes: None,
            picture: None,
            labels: vec![],
            controls: vec![],
            links: links(languages::has_several()),
            shelves: vec![],
            heading: (0.0, 0.0),
            facts: Facts::default(),
            radios: Radios::default(),
            waits: false,
            volume: 0.0,
            brightness: None,
            hovered: None,
            held: None,
            focused: None,
            tick: 0,
        })
    }

    pub fn is_open(&self) -> bool {
        self.card.is_shown
    }

    /// Opens next to the status bar, with the parts this PC has.
    #[allow(clippy::too_many_arguments)]
    pub fn open(
        &mut self,
        facts: &Facts,
        brightness: Option<f64>,
        settings: &Settings,
        scene: Theme,
        spot: BarSpot,
        bar: RECT,
        area: RECT,
        scale: f32,
    ) -> Result<()> {
        let big = settings.big_status_bar;
        let sizes = Sizes {
            scene,
            big,
            scale,
            cell: (3.0 * scale).round() as i32,
            columns: if big { 81 } else { 63 },
            font: if big { 14.0 } else { 12.0 },
        };
        (self.sizes, self.facts, self.brightness, self.volume) =
            (Some(sizes.clone()), facts.clone(), brightness, facts.volume.unwrap_or(0.0));
        (self.hovered, self.held, self.focused, self.waits) = (None, None, None, false);
        let (width, height) = self.arrange(&sizes)?;

        let gap = (GAP_TO_BAR * scale).round() as i32;
        let left = if spot == BarSpot::TopMiddle { (bar.left + bar.right - width) / 2 } else { bar.right - width };
        let to_edge = (GAP_TO_EDGE * scale).round() as i32;
        let left = left.min(area.right - to_edge - width).max(area.left + to_edge);
        let opens_up = spot == BarSpot::BottomRight;
        let top = if opens_up { bar.top - gap - height } else { bar.bottom + (art::ROOM_ABOVE + 1) * sizes.cell };
        let frame = Frame {
            scene: (!settings.look.no_scenery).then_some(sizes.scene),
            scale,
            rounding: 1.0,
            cell: sizes.cell,
            hangs: false,
            with_things: true,
        };
        self.card.arrange(RECT { left, top, right: left + width, bottom: top + height }, frame)?;
        self.draw()?;
        self.card.come_in(if opens_up { 12.0 } else { -12.0 } * scale)?;
        self.card.show()
    }

    pub fn dismiss(&mut self) {
        self.held = None;
        self.card.hide();
    }

    /// Shows new readings. While the person drags a slider, their own value counts.
    pub fn show(&mut self, facts: &Facts) -> Result<()> {
        if !self.is_open() || self.facts == *facts {
            return Ok(());
        }
        self.facts = facts.clone();
        if let Some(volume) = facts.volume.filter(|_| self.held != Some(Control::Volume)) {
            self.volume = volume;
        }
        if let Some(sizes) = self.sizes.clone() {
            self.arrange(&sizes)?; // Its height was settled when it opened.
        }
        self.draw()
    }

    pub fn show_radios(&mut self, radios: Radios) -> Result<()> {
        (self.radios, self.waits) = (radios, false);
        self.redraw()
    }

    fn redraw(&mut self) -> Result<()> {
        if let (true, Some(sizes)) = (self.is_open(), self.sizes.clone()) {
            self.arrange(&sizes)?;
            self.draw()?;
        }
        Ok(())
    }

    /// Lets the picture move on by one step.
    pub fn step(&mut self) -> Result<()> {
        if !self.is_open() {
            return Ok(());
        }
        self.tick += 1;
        self.draw()
    }

    /// Puts everything below each other, and returns the size of it all.
    fn arrange(&mut self, sizes: &Sizes) -> Result<(i32, i32)> {
        let Sizes { big, scale, cell, columns, font, ref scene } = *sizes;
        let graphics = self.graphics.clone();
        let (left, width) = (((PADDING + BORDER) * scale).round(), (columns * cell) as f32);
        let text = |text: &str, font: Font, size: f32| graphics.text(text, font, size * scale, width);
        let mut y = left;
        let (mut labels, mut controls) = (vec![], vec![]);
        self.picture = None;
        if let Some(battery) = &self.facts.battery {
            let height = (PICTURE_ROWS * cell) as f32;
            self.picture = Some(Place { x: left, y, width, height });
            y += height + (5.0 * scale).round();
            let percent = text(&format!("{}%", battery.percent), Font::Bold, if big { 21.0 } else { 18.0 })?;
            let mood = text(mood(battery, scene), Font::Text, font - 1.0)?;
            let line = percent.height;
            labels.push(Label {
                x: left + width - mood.width,
                y: y + ((line - mood.height) / 2.0).round(),
                text: mood,
                color: MUTED,
            });
            labels.push(Label { x: left, y, text: percent, color: LIGHT });
            y += line.round() + (4.0 * scale).round();
        }

        let row = (if big { 36.0 } else { 28.0 } * scale).round();
        for (i, (control, name, state)) in (0..)
            .zip([(Control::WiFi, "Wi-Fi", self.radios.wifi), (Control::Bluetooth, "Bluetooth", self.radios.bluetooth)])
        {
            let half = (width / 2.0).round();
            let place = Place { x: left + i as f32 * half, y, width: half - (6.0 * scale).round(), height: row };
            let name = text(name, Font::Text, font)?;
            labels.push(Label {
                x: place.x + (4.0 * scale).round(),
                y: y + ((row - name.height) / 2.0).round(),
                text: name,
                color: if state.is_some() { LIGHT } else { OFF },
            });
            controls.push((control, place));
        }
        y += row + (2.0 * scale).round();

        for (control, name, exists) in [
            (Control::Volume, "Volume", self.facts.volume.is_some()),
            (Control::Brightness, "Brightness", self.brightness.is_some()),
        ] {
            if exists {
                let name = text(name, Font::Text, font - 1.0)?;
                let height = name.height.round();
                labels.push(Label { x: left, y, text: name, color: MUTED });
                y += height;
                controls.push((control, Place { x: left, y, width, height: (SLIDER_ROWS * cell) as f32 }));
                y += (SLIDER_ROWS * cell) as f32 + (5.0 * scale).round();
            }
        }

        let mut line = |words: &str, size: f32, color: u32, y: &mut f32| -> Result<()> {
            let words = text(words, Font::Text, size)?;
            let height = words.height.round();
            labels.push(Label { x: left, y: *y, text: words, color });
            *y += height;
            Ok(())
        };
        if self.facts.uses_claude {
            line("Claude", font - 1.0, MUTED, &mut y)?;
            line(&claude_left(&self.facts), font, LIGHT, &mut y)?;
            y += (4.0 * scale).round();
        }
        self.heading = (left, y);
        y += text("Open", Font::Text, font)?.height.round();
        let cell = small_cell(big, scale) as f32;
        let place = Place {
            x: left,
            y: 0.0,
            width: (width / cell).floor() * cell,
            height: (art::ROOM_ABOVE + art::OVERHANG) as f32 * cell,
        };
        self.shelves.clear();
        for start in (0..self.links.len()).step_by(ON_SHELF) {
            let shelf = Place { y, ..place };
            let room = shelf.width / ON_SHELF as f32;
            for i in 0..ON_SHELF.min(self.links.len() - start) {
                let x = left + i as f32 * room;
                controls.push((Control::Link(start + i), Place { x, width: room, ..shelf }));
            }
            self.shelves.push(shelf);
            y += shelf.height;
        }
        (self.labels, self.controls) = (labels, controls);
        Ok(((width + 2.0 * left) as i32, (y + left).round() as i32))
    }

    fn draw(&self) -> Result<()> {
        let Some(sizes) = &self.sizes else { return Ok(()) };
        let Sizes { ref scene, big, scale, font, .. } = *sizes;
        self.card.draw(|pen| {
            if let (Some(place), Some(battery)) = (self.picture, &self.facts.battery) {
                let mut on = Canvas::new(sizes.columns, PICTURE_ROWS);
                art::battery_scene(
                    &mut on,
                    scene,
                    battery.percent as f64 / 100.0,
                    battery.plugged_in,
                    watch::hour(),
                    self.tick,
                );
                round_corners(&mut on);
                pen.picture(&on.premultiplied(), on.width, on.height, place, true)?;
            }
            for (i, (control, place)) in self.controls.iter().enumerate() {
                let is_slider = matches!(control, Control::Volume | Control::Brightness);
                if self.hovered == Some(*control) && !is_slider {
                    pen.fill(*place, 7.0 * scale, HOVERED)?;
                }
                self.draw_control(pen, *control, *place, sizes)?;
                if self.focused == Some(i) {
                    pen.outline(*place, 7.0 * scale, scale.round().max(1.0), FOCUS)?;
                }
            }
            for (shelf, links) in self.shelves.iter().zip(self.links.chunks(ON_SHELF)) {
                let mut on =
                    Canvas::new((shelf.width / small_cell(big, scale) as f32) as i32, art::ROOM_ABOVE + art::OVERHANG);
                let pictures: Vec<_> = links.iter().map(|link| link.picture).collect();
                art::shelf(&mut on, scene, &pictures, ON_SHELF as i32);
                pen.picture(&on.premultiplied(), on.width, on.height, *shelf, true)?;
            }
            let (words, color) = match self.named() {
                Some(name) => (format!("Open {name}"), LIGHT),
                None => ("Open".into(), MUTED),
            };
            let words = self.graphics.text(&words, Font::Text, font * scale, (sizes.columns * sizes.cell) as f32)?;
            pen.text(&words, self.heading.0.round(), self.heading.1.round(), color)?;
            self.labels
                .iter()
                .try_for_each(|label| pen.text(&label.text, label.x.round(), label.y.round(), label.color))
        })
    }

    /// The link that the mouse is on, or else the keyboard.
    fn named(&self) -> Option<&'static str> {
        let focused = self.focused.and_then(|i| self.controls.get(i)).map(|(control, _)| *control);
        match self.hovered.or(focused)? {
            Control::Link(i) => self.links.get(i).map(|link| link.name),
            _ => None,
        }
    }

    fn draw_control(
        &self,
        pen: &Pen,
        control: Control,
        place: Place,
        &Sizes { ref scene, big, scale, columns, .. }: &Sizes,
    ) -> Result<()> {
        let mut slider = Canvas::new(columns, SLIDER_ROWS);
        match control {
            Control::WiFi | Control::Bluetooth => {
                let is_on = if control == Control::WiFi { self.radios.wifi } else { self.radios.bluetooth };
                let mut on = Canvas::new(14, 7);
                art::switch(&mut on, scene, is_on == Some(true), self.graphics.style().accent);
                let cell = small_cell(big, scale) as f32;
                let (width, height) = (14.0 * cell, 7.0 * cell);
                let at = Place {
                    x: place.x + place.width - width - (4.0 * scale).round(),
                    y: place.y + ((place.height - height) / 2.0).round(),
                    width,
                    height,
                };
                return pen.picture(&on.premultiplied(), on.width, on.height, at, true);
            }
            Control::Volume => art::volume_slider(&mut slider, scene, self.volume),
            Control::Brightness => art::brightness_slider(&mut slider, self.brightness.unwrap_or(0.0)),
            Control::Link(_) => return Ok(()),
        }
        pen.picture(&slider.premultiplied(), slider.width, slider.height, place, true)
    }

    // The mouse and the keyboard.

    pub fn control_at(&self, x: i32, y: i32) -> Option<Control> {
        self.controls.iter().find(|(_, place)| place.contains(x as f32, y as f32)).map(|(control, _)| *control)
    }

    /// The middle of a control, in pixels from the corner.
    pub fn middle_of(&self, i: usize) -> Option<(i32, i32)> {
        self.controls
            .get(i)
            .map(|(_, place)| ((place.x + place.width / 2.0) as i32, (place.y + place.height / 2.0) as i32))
    }

    /// For screen readers: the controls by their numbers, then what else it says.
    pub fn things(&self) -> Vec<Thing> {
        let controls = self.controls.iter().enumerate().map(|(i, (control, place))| {
            let (name, role) = match control {
                Control::WiFi => ("Wi-Fi", Role::Switch(self.radios.wifi == Some(true))),
                Control::Bluetooth => ("Bluetooth", Role::Switch(self.radios.bluetooth == Some(true))),
                Control::Volume => ("Volume", Role::Slider((self.volume * 100.0).round())),
                Control::Brightness => ("Brightness", Role::Slider((self.brightness.unwrap_or(0.0) * 100.0).round())),
                Control::Link(i) => (self.links.get(*i).map_or("", |link| link.name), Role::Button),
            };
            let is_off = match control {
                Control::WiFi => self.radios.wifi.is_none(),
                Control::Bluetooth => self.radios.bluetooth.is_none(),
                _ => false,
            };
            Thing::new(i, name, role, on_screen(self.card.window, *place)).off(is_off).focused(self.focused == Some(i))
        });
        let battery = self.facts.battery.as_ref().map(describe);
        let claude = self.facts.uses_claude.then(|| format!("Claude: {}", claude_left(&self.facts)));
        let says = battery.into_iter().chain(claude).enumerate();
        let place = self.picture.map_or(RECT::default(), |place| on_screen(self.card.window, place));
        controls.chain(says.map(|(i, text)| Thing::new(self.controls.len() + i, text, Role::Text, place))).collect()
    }

    /// Acts like a click on a control. A slider goes to this value, from 0 to 100.
    pub fn use_thing(&mut self, i: usize, value: isize) -> Result<Option<Deed>> {
        match self.controls.get(i).map(|(control, _)| *control) {
            Some(slider @ (Control::Volume | Control::Brightness)) => self.set(slider, value as f64 / 100.0),
            Some(control) => Ok(self.use_control(control)),
            None => Ok(None),
        }
    }

    pub fn mouse_moved(&mut self, x: i32, y: i32) -> Result<Option<Deed>> {
        if let Some(held @ (Control::Volume | Control::Brightness)) = self.held {
            return self.slide_to(held, x);
        }
        self.hover(self.control_at(x, y)).map(|_| None)
    }

    pub fn hover(&mut self, over: Option<Control>) -> Result<()> {
        if over == std::mem::replace(&mut self.hovered, over) {
            return Ok(());
        }
        self.draw()
    }

    pub fn press(&mut self, x: i32, y: i32) -> Result<Option<Deed>> {
        self.held = self.control_at(x, y);
        self.focused = None;
        match self.held {
            Some(slider @ (Control::Volume | Control::Brightness)) => self.slide_to(slider, x),
            _ => self.draw().map(|_| None),
        }
    }

    pub fn release(&mut self, x: i32, y: i32) -> Option<Deed> {
        let held = self.held.take()?;
        if self.control_at(x, y) == Some(held) {
            self.use_control(held)
        } else {
            None
        }
    }

    /// The mouse was taken away in the middle of a press.
    pub fn let_go(&mut self) {
        self.held = None;
    }

    pub fn wheel(&mut self, x: i32, y: i32, steps: f64) -> Result<Option<Deed>> {
        self.control_at(x, y).map_or(Ok(None), |control| self.nudge(control, steps * 0.02))
    }

    fn slide_to(&mut self, slider: Control, x: i32) -> Result<Option<Deed>> {
        let (Some((_, place)), Some(sizes)) =
            (self.controls.iter().find(|(control, _)| *control == slider), &self.sizes)
        else {
            return Ok(None);
        };
        let value = art::slider_value(sizes.columns, (x as f32 - place.x) as f64 / sizes.cell as f64 - 0.5);
        self.set(slider, value)
    }

    fn nudge(&mut self, slider: Control, by: f64) -> Result<Option<Deed>> {
        match slider {
            Control::Volume => self.set(slider, self.volume + by),
            Control::Brightness => self.set(slider, self.brightness.unwrap_or(0.0) + by),
            _ => Ok(None),
        }
    }

    fn set(&mut self, slider: Control, value: f64) -> Result<Option<Deed>> {
        let value = (value * 100.0).round().clamp(0.0, 100.0) / 100.0;
        let before = if slider == Control::Volume {
            std::mem::replace(&mut self.volume, value)
        } else {
            self.brightness.replace(value).unwrap_or(0.0)
        };
        if value == before {
            return Ok(None);
        }
        self.draw()?;
        Ok(Some(Deed::Ask(if slider == Control::Volume { Ask::Volume(value) } else { Ask::Brightness(value) })))
    }

    fn use_control(&mut self, control: Control) -> Option<Deed> {
        let switch = match control {
            Control::WiFi => Ask::WiFi(!self.radios.wifi?),
            Control::Bluetooth => Ask::Bluetooth(!self.radios.bluetooth?),
            Control::Link(i) => return self.links.get(i).map(|link| link.deed),
            Control::Volume | Control::Brightness => return None,
        };
        (!std::mem::replace(&mut self.waits, true)).then_some(Deed::Ask(switch))
    }

    pub fn key(&mut self, key: VIRTUAL_KEY, shift: bool) -> Result<Option<Deed>> {
        let count = self.controls.len();
        let focused = self.focused.and_then(|i| self.controls.get(i)).map(|(control, _)| *control);
        let is_slider = matches!(focused, Some(Control::Volume | Control::Brightness));
        let back = match key {
            VK_ESCAPE => return Ok(Some(Deed::Dismiss)),
            VK_RETURN | VK_SPACE => return Ok(focused.and_then(|control| self.use_control(control))),
            VK_LEFT | VK_RIGHT if is_slider => {
                return focused.map_or(Ok(None), |slider| self.nudge(slider, if key == VK_LEFT { -0.02 } else { 0.02 }))
            }
            VK_TAB => shift,
            VK_UP | VK_LEFT => true,
            VK_DOWN | VK_RIGHT => false,
            _ => return Ok(None),
        };
        self.hovered = None;
        self.focused = Some(match self.focused {
            None => {
                if back {
                    count - 1
                } else {
                    0
                }
            }
            Some(i) => (i + if back { count - 1 } else { 1 }) % count,
        });
        self.draw().map(|_| None)
    }
}

/// For the switches and what is on the shelves.
fn small_cell(big: bool, scale: f32) -> i32 {
    ((if big { 2.5 } else { 2.0 } * scale) as i32).max(1)
}

/// Leaves the corner pixels out, so the picture fits the round glass.
fn round_corners(on: &mut Canvas) {
    let (right, bottom) = (on.width - 1, on.height - 1);
    for (x, y) in [(0, 0), (1, 0), (0, 1)] {
        for (x, y) in [(x, y), (right - x, y), (x, bottom - y), (right - x, bottom - y)] {
            on.erase(x, y);
        }
    }
}

fn claude_left(facts: &Facts) -> String {
    facts.usage_resets_at.map_or("No current reading".into(), |resets_at| {
        format!("{:.0}% left, resets at {}", facts.claude_left() * 100.0, watch::local_time(resets_at))
    })
}

fn mood(battery: &Battery, theme: &Theme) -> &'static str {
    let [snow, grass, cherry] = match battery {
        Battery { saver_on: true, .. } => ["Battery saver is on"; 3],
        Battery { plugged_in: true, percent: ..100, .. } => {
            ["Freezing solid again", "Growing back", "Blossoming again"]
        }
        Battery { percent: 61.., .. } => ["Frosty and solid", "In full bloom", "Full of blossoms"],
        Battery { percent: 30.., .. } => ["Starting to melt", "Getting thirsty", "Petals falling"],
        _ => ["Melting, plug in", "Wilting, plug in", "Almost bare, plug in"],
    };
    match theme {
        Theme::Ready(SceneKind::Snow) => snow,
        Theme::Ready(SceneKind::Grass) => grass,
        Theme::Ready(SceneKind::CherryBlossom) => cherry,
        Theme::Own(_) => match battery {
            Battery { saver_on: true, .. } => snow,
            Battery { plugged_in: true, percent: ..100, .. } => "Getting stronger",
            Battery { percent: 61.., .. } => "Feeling great",
            Battery { percent: 30.., .. } => "Getting tired",
            _ => "Worn out, plug in",
        },
    }
}
