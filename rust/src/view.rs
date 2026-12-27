//! Everything of the dock that is seen: its glass and what is on it. It all hangs on one visual,
//! so it can only move together. Clicks go through; an empty window under the dock takes them.
use crate::apps::DockItem;
use crate::graphics::{color, paint, Font, Graphics, Place, Text, LIGHT};
use crate::icon::Icon;
use crate::layout::{self, arrange, is_upright, Item, Layout, Part, CELL};
use crate::look::{Along, Look, Piece};
use crate::scene::DockEdge;
use crate::status::{Battery, Network, Track};
use std::sync::Arc;
use windows::core::{h, Interface, Result};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::TimeSpan;
use windows::UI::Composition::*;

const ICON: f32 = 24.0;
const START_ICON: f32 = 21.0;
const FAINT: u32 = 0x33FFFFFF;
pub const HOVERED: u32 = 0x26FFFFFF;

/// What the dock says at the moment.
#[derive(Clone, Default, PartialEq)]
pub struct Facts {
    pub apps: Vec<DockItem>,
    pub track: Option<Track>,
    /// Used percent and the time left, such as "2h 5m".
    pub usage: Option<(f64, String)>,
    /// In seconds since 1970, in UTC.
    pub usage_resets_at: Option<i64>,
    pub network: Option<Network>,
    pub battery: Option<Battery>,
    /// From 0 to 1, or None without speakers.
    pub volume: Option<f64>,
    /// Without any reading of Claude Code ever, there is no point in showing it.
    pub uses_claude: bool,
    pub time: String,
    pub date: String,
    /// The status bar shows the readings and the time, so the dock leaves them out.
    pub is_short: bool,
}

impl Facts {
    /// Only what the status bar and its panel show, so that nothing else makes them draw again.
    pub fn for_bar(&self) -> Facts {
        Facts {
            usage: self.usage.clone(),
            usage_resets_at: self.usage_resets_at,
            network: self.network.clone(),
            battery: self.battery.clone(),
            volume: self.volume,
            uses_claude: self.uses_claude,
            time: self.time.clone(),
            ..Facts::default()
        }
    }

    /// Only what the dock shows, next to a status bar or without one.
    pub fn for_dock(&self, is_short: bool, (time, date): (String, String)) -> Facts {
        let (apps, track) = (self.apps.clone(), self.track.clone());
        if is_short {
            return Facts { apps, track, is_short, ..Facts::default() };
        }
        Facts {
            apps,
            track,
            usage: self.usage.clone(),
            usage_resets_at: self.usage_resets_at,
            network: self.network.clone(),
            battery: self.battery.clone(),
            time,
            date,
            ..Facts::default()
        }
    }

    /// How much is left of Claude's 5-hour limit, from 0 to 1.
    pub fn claude_left(&self) -> f64 {
        self.usage.as_ref().map_or(0.0, |(used, _)| (1.0 - used / 100.0).clamp(0.0, 1.0))
    }
}

/// A text at a place on the dock.
struct Label {
    text: Text,
    x: f32,
    y: f32,
}

pub struct View {
    graphics: Graphics,
    pub root: ContainerVisual,
    dock: ContainerVisual,
    icons: Vec<(Part, SpriteVisual, f32)>, // With how far down each one rests.
    music_buttons: Vec<(Part, Place)>,     // Inside the music part.
    light: ShapeVisual,                    // Behind the flat button under the mouse.
    pub layout: Layout,
    scale: f32,
    hovered: Option<Part>,
}

impl View {
    pub fn new(graphics: Graphics, scale: f32) -> Result<Self> {
        let root = graphics.compositor.CreateContainerVisual()?;
        let dock = graphics.compositor.CreateContainerVisual()?;
        root.Children()?.InsertAtTop(&dock)?;
        let light = graphics.compositor.CreateShapeVisual()?;
        let layout = Layout { width: 0.0, height: 0.0, places: vec![] };
        Ok(View { graphics, root, dock, icons: vec![], music_buttons: vec![], light, layout, scale, hovered: None })
    }

    pub fn graphics(&self) -> &Graphics {
        &self.graphics
    }

    pub fn compositor(&self) -> &Compositor {
        &self.graphics.compositor
    }

    /// For a screen with another scaling. Everything has to be shown and placed again afterwards.
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
    }

    /// The dock's size in pixels.
    pub fn size(&self) -> (i32, i32) {
        ((self.layout.width * self.scale).round() as i32, (self.layout.height * self.scale).round() as i32)
    }

    /// Rebuilds the dock for new facts or another edge.
    pub fn show(&mut self, facts: &Facts, edge: DockEdge, look: &Look) -> Result<()> {
        let upright = is_upright(edge);
        self.music_buttons.clear();
        let mut labels = vec![]; // With places inside their part, until the layout is known.
        let mut items = vec![Item::new(Part::Start, CELL.0, CELL.1)];
        if look.shows(Piece::Search) {
            let search = self.text("\u{E721}", Font::Symbols, 15.0)?;
            items.push(Item::new(Part::Search, search.width + 12.0, search.height + 6.0));
            labels.push((Part::Search, Label { x: 6.0, y: 3.0, text: search }));
        }
        items.extend((0..facts.apps.len()).map(|i| Item::new(Part::App(i), CELL.0, CELL.1)));
        let line = || {
            if upright {
                Item::new(Part::Line, 22.0, 1.5).spaced(7.0, 7.0)
            } else {
                Item::new(Part::Line, 1.5, 22.0).spaced(8.0, 8.0)
            }
        };
        let mut groups = [vec![], vec![]];
        if let Some(track) = facts.track.as_ref().filter(|_| look.shows(Piece::Music)) {
            groups[0].push(self.music(track, upright, &mut labels)?);
        }
        if look.shows(Piece::Usage) && !facts.is_short {
            groups[0].push(self.usage(facts.usage.as_ref(), upright, &mut labels)?);
        }
        if look.shows(Piece::Tray) {
            let tray = self.text("\u{E70E}", Font::Symbols, 12.0)?;
            groups[1].push(Item::new(Part::Tray, tray.width + 12.0, tray.height + 6.0));
            labels.push((Part::Tray, Label { x: 6.0, y: 3.0, text: tray }));
        }
        if look.shows(Piece::Status) && !facts.is_short {
            groups[1].push(self.status(facts, upright, &mut labels)?);
        }
        if look.shows(Piece::Clock) && !facts.is_short {
            groups[1].push(self.clock(facts, upright, &mut labels)?);
        }
        for group in groups.into_iter().filter(|group| !group.is_empty()) {
            items.push(line());
            items.extend(group);
        }

        self.layout = arrange(upright, &items);
        self.build(facts, &labels)
    }

    fn text(&self, text: &str, font: Font, size: f32) -> Result<Text> {
        self.graphics.text(text, font, size * self.scale, 1000.0 * self.scale).map(|t| Text::scaled(t, self.scale))
    }

    fn music(&mut self, track: &Track, upright: bool, labels: &mut Vec<(Part, Label)>) -> Result<Item> {
        let mut parts = vec![];
        if !upright {
            parts.push((None, self.text("\u{E8D6}", Font::Symbols, 15.0)?, 4.0, 8.0));
            parts.push((
                None,
                Text::scaled(
                    self.graphics.text(&track.label, Font::Text, 12.0 * self.scale, 150.0 * self.scale)?,
                    self.scale,
                ),
                0.0,
                4.0,
            ));
        }
        let play_or_pause = if track.is_playing { "\u{E769}" } else { "\u{E768}" };
        for (button, symbol) in
            [(Part::Previous, "\u{E892}"), (Part::PlayPause, play_or_pause), (Part::Next, "\u{E893}")]
        {
            parts.push((Some(button), self.text(symbol, Font::Symbols, 14.0)?, 6.0, 6.0));
        }
        let mut at = 0.0;
        let across = 26.0;
        for (button, text, before, after) in parts {
            let (width, height) = (text.width, text.height);
            if let Some(button) = button {
                let place = if upright {
                    Place { x: 0.0, y: at, width: across, height: height + 6.0 }
                } else {
                    Place { x: at, y: 3.0, width: before + width + after, height: 20.0 }
                };
                self.music_buttons.push((button, place));
            }
            let (x, y) =
                if upright { ((across - width) / 2.0, at + 3.0) } else { (at + before, (across - height) / 2.0) };
            labels.push((Part::Music, Label { text, x, y }));
            at += if upright { height + 6.0 } else { before + width + after };
        }
        Ok(if upright {
            Item::new(Part::Music, across, at).spaced(0.0, 6.0)
        } else {
            Item::new(Part::Music, at, across).spaced(0.0, 10.0)
        })
    }

    fn usage(&self, usage: Option<&(f64, String)>, upright: bool, labels: &mut Vec<(Part, Label)>) -> Result<Item> {
        let time = usage.map_or("–", |(_, time)| time.as_str());
        if !upright {
            let text = self.text(&format!("Claude {time}"), Font::Text, 12.0)?;
            let height = text.height + 8.0;
            labels.push((Part::Usage, Label { text, x: 0.0, y: 0.0 }));
            return Ok(Item::new(Part::Usage, 92.0, height).spaced(4.0, 4.0));
        }
        let mut height = 0.0;
        for line in ["Claude", time] {
            let text = self.text(line, Font::Text, 10.0)?;
            let (x, y) = ((36.0 - text.width) / 2.0, height);
            height += text.height;
            labels.push((Part::Usage, Label { text, x, y }));
        }
        Ok(Item::new(Part::Usage, 36.0, height + 8.0))
    }

    fn status(&self, facts: &Facts, upright: bool, labels: &mut Vec<(Part, Label)>) -> Result<Item> {
        let network = match &facts.network {
            None => '\u{F384}',
            Some(network) if !network.is_wifi => '\u{E839}',
            Some(network) => match network.bars {
                0 | 1 => '\u{E872}',
                2 => '\u{E873}',
                3 => '\u{E874}',
                _ => '\u{E701}',
            },
        };
        let mut parts = vec![(self.text(&network.to_string(), Font::Symbols, 16.0)?, 0.0)];
        if let Some(battery) = &facts.battery {
            let level = (battery.percent / 10) as u32;
            let symbol = match (battery.plugged_in, level) {
                (true, 10) => 0xEA93,
                (true, _) => 0xE85A + level,
                (false, 10) => 0xE83F,
                (false, _) => 0xE850 + level,
            };
            let symbol = char::from_u32(symbol).expect("a symbol in the font").to_string();
            parts.push((self.text(&symbol, Font::Symbols, 18.0)?, if upright { 6.0 } else { 10.0 }));
            parts.push((
                self.text(&format!("{}%", battery.percent), Font::Text, if upright { 10.0 } else { 12.0 })?,
                if upright { 0.0 } else { 5.0 },
            ));
        }
        let side = |t: &Text| if upright { t.width } else { t.height };
        let across = parts.iter().map(|(text, _)| side(text)).fold(0.0, f32::max);
        let (pad_across, mut at) = if upright { (2.0, 4.0) } else { (3.0, 6.0) };
        let end = at;
        for (text, before) in parts {
            at += before;
            let middle = pad_across + (across - side(&text)) / 2.0;
            let (x, y) = if upright { (middle, at) } else { (at, middle) };
            at += if upright { text.height } else { text.width };
            labels.push((Part::Status, Label { text, x, y }));
        }
        let across = across + 2.0 * pad_across;
        Ok(if upright { Item::new(Part::Status, across, at + end) } else { Item::new(Part::Status, at + end, across) })
    }

    fn clock(&self, facts: &Facts, upright: bool, labels: &mut Vec<(Part, Label)>) -> Result<Item> {
        let (pad_x, pad_y) = if upright { (2.0, 4.0) } else { (6.0, 3.0) };
        let time = self.text(&facts.time, Font::Text, 12.0)?;
        let date = self.text(&facts.date, Font::Text, if upright { 10.0 } else { 12.0 })?;
        let width = time.width.max(date.width);
        let (first, height) = (time.height, time.height + date.height);
        for (text, y) in [(time, 0.0), (date, first)] {
            let x = if upright { (width - text.width) / 2.0 } else { 0.0 };
            labels.push((Part::Clock, Label { text, x: pad_x + x, y: pad_y + y }));
        }
        Ok(Item::new(Part::Clock, width + 2.0 * pad_x, height + 2.0 * pad_y))
    }

    /// A place in pixels. Edges land on whole pixels, so nothing looks blurred.
    fn pixels(&self, place: Place) -> Place {
        let at = |v: f32| (v * self.scale).round();
        Place {
            x: at(place.x),
            y: at(place.y),
            width: at(place.x + place.width) - at(place.x),
            height: at(place.y + place.height) - at(place.y),
        }
    }

    fn build(&mut self, facts: &Facts, labels: &[(Part, Label)]) -> Result<()> {
        let (graphics, scale) = (&self.graphics, self.scale);
        let compositor = &graphics.compositor;
        let (width, height) = self.size();
        let size = Vector2 { X: width as f32, Y: height as f32 };
        let whole = Place { x: 0.0, y: 0.0, width: size.X, height: size.Y };
        self.dock.Children()?.RemoveAll()?;
        self.dock.SetSize(size)?;

        self.dock.Children()?.InsertAtTop(&graphics.glass(size.X, size.Y, scale)?)?;
        self.light.Shapes()?.Clear()?;
        self.light.SetSize(size)?;
        self.dock.Children()?.InsertAtTop(&self.light)?;

        // Everything that does not move by itself is one picture.
        let still = graphics.surface(size.X, size.Y)?;
        paint(&still, |pen| {
            for (part, place) in &self.layout.places {
                match part {
                    Part::Line => pen.fill(self.pixels(*place), 0.0, FAINT)?,
                    Part::Usage => {
                        let bar = Place { y: place.y + place.height - 5.0, height: 5.0, ..*place };
                        pen.fill(self.pixels(bar), 2.5 * scale, FAINT)?;
                        let used =
                            facts.usage.as_ref().map_or(0.0, |(percent, _)| percent.clamp(0.0, 100.0) as f32 / 100.0);
                        if used > 0.0 {
                            pen.fill(
                                self.pixels(Place { width: bar.width * used, ..bar }),
                                2.5 * scale,
                                graphics.style().accent,
                            )?;
                        }
                    }
                    Part::App(i) => {
                        let app = &facts.apps[*i];
                        if !app.windows.is_empty() {
                            let wide = if app.is_active { 12.0 } else { 4.0 };
                            pen.fill(
                                self.pixels(Place {
                                    x: place.x + (place.width - wide) / 2.0,
                                    y: place.y + 33.5,
                                    width: wide,
                                    height: 3.0,
                                }),
                                1.5 * scale,
                                LIGHT,
                            )?;
                        }
                    }
                    _ => (),
                }
            }
            for (part, label) in labels {
                let place = self.layout.places.iter().find(|(p, _)| p == part).expect("every label has a part").1;
                pen.text(
                    &label.text,
                    ((place.x + label.x) * scale).round(),
                    ((place.y + label.y) * scale).round(),
                    LIGHT,
                )?;
            }
            Ok(())
        })?;
        graphics.sprite(&self.dock, &compositor.CreateSurfaceBrushWithSurface(&still)?.cast()?, whole)?;

        let mut icons = vec![];
        for (part, place) in &self.layout.places {
            let (icon, side, letter) = match part {
                Part::Start => (Some(Arc::new(start_icon())), START_ICON, None),
                Part::App(i) => (facts.apps[*i].icon.clone(), ICON, facts.apps[*i].name.chars().next()),
                _ => continue,
            };
            let at = self.pixels(Place {
                x: place.x + (place.width - side) / 2.0,
                y: place.y + (place.height - side) / 2.0,
                width: side,
                height: side,
            });
            let surface = graphics.surface(at.width, at.height)?;
            let letter = self.text(&letter.unwrap_or('?').to_uppercase().to_string(), Font::Text, 18.0)?;
            paint(&surface, |pen| match &icon {
                Some(icon) => pen.icon(icon, Place { x: 0.0, y: 0.0, ..at }),
                None => pen.text(
                    &letter,
                    (at.width - letter.width * scale) / 2.0,
                    (at.height - letter.height * scale) / 2.0,
                    LIGHT,
                ),
            })?;
            let sprite =
                graphics.sprite(&self.dock, &compositor.CreateSurfaceBrushWithSurface(&surface)?.cast()?, at)?;
            sprite.SetCenterPoint(Vector3 { X: at.width / 2.0, Y: at.height / 2.0, Z: 0.0 })?;
            icons.push((*part, sprite, at.y));
        }
        self.icons = icons;
        self.hovered = None;
        Ok(())
    }

    /// Which part is at this place on the dock, in pixels from its top left corner.
    pub fn part_at(&self, x: f32, y: f32) -> Option<Part> {
        let (x, y) = (x / self.scale, y / self.scale);
        let (part, place) =
            self.layout.places.iter().find(|(part, place)| *part != Part::Line && place.contains(x, y))?;
        let button = self
            .music_buttons
            .iter()
            .find(|(_, inside)| *part == Part::Music && inside.contains(x - place.x, y - place.y));
        Some(button.map_or(*part, |(button, _)| *button))
    }

    /// Where a part is, in pixels from the dock's top left corner.
    pub fn place_of(&self, part: Part) -> Option<Place> {
        let find = |places: &[(Part, Place)], part| places.iter().find(|(p, _)| *p == part).map(|(_, place)| *place);
        let place = find(&self.layout.places, part).or_else(|| {
            let (music, inside) = (find(&self.layout.places, Part::Music)?, find(&self.music_buttons, part)?);
            Some(Place { x: music.x + inside.x, y: music.y + inside.y, ..inside })
        })?;
        Some(self.pixels(place))
    }

    /// Moves everything this far away from its place.
    pub fn move_by(&self, (x, y): (i32, i32)) -> Result<()> {
        self.root.SetOffset(Vector3 { X: x as f32, Y: y as f32, Z: 0.0 })
    }

    /// Lets the icon under the mouse grow and the previous one shrink back.
    pub fn hover(&mut self, part: Option<Part>) -> Result<()> {
        if part == self.hovered {
            return Ok(());
        }
        for (icon, sprite, rest) in &self.icons {
            let size = if Some(*icon) == part { 1.12 } else { 1.0 };
            if Some(*icon) != part && Some(*icon) != self.hovered {
                continue;
            }
            let compositor = self.compositor();
            let grow = compositor.CreateVector3KeyFrameAnimation()?;
            let steady = compositor.CreateLinearEasingFunction()?;
            grow.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: size, Y: size, Z: 1.0 }, &steady)?;
            grow.SetDuration(milliseconds(150))?;
            sprite.StartAnimation(h!("Scale"), &grow)?;
            let lift = compositor.CreateScalarKeyFrameAnimation()?;
            lift.InsertKeyFrameWithEasingFunction(
                1.0,
                rest - if size > 1.0 { 3.0 * self.scale } else { 0.0 },
                &steady,
            )?;
            lift.SetDuration(milliseconds(150))?;
            sprite.StartAnimation(h!("Offset.Y"), &lift)?;
        }
        self.light.Shapes()?.Clear()?;
        let flat = part.filter(|part| !matches!(part, Part::Start | Part::App(_) | Part::Music | Part::Usage));
        if let Some(place) = flat.and_then(|part| self.place_of(part)) {
            let compositor = self.compositor();
            let shape = compositor.CreateRoundedRectangleGeometry()?;
            shape.SetOffset(Vector2 { X: place.x, Y: place.y })?;
            shape.SetSize(Vector2 { X: place.width, Y: place.height })?;
            shape.SetCornerRadius(Vector2 { X: 8.0 * self.scale, Y: 8.0 * self.scale })?;
            let shape = compositor.CreateSpriteShapeWithGeometry(&shape)?;
            shape.SetFillBrush(&compositor.CreateColorBrushWithColor(color(HOVERED))?)?;
            self.light.Shapes()?.Append(&shape)?;
        }
        self.hovered = part;
        Ok(())
    }

    /// Makes a held down icon fainter, or none.
    pub fn hold(&self, part: Option<Part>) -> Result<()> {
        self.icons
            .iter()
            .try_for_each(|(icon, sprite, _)| sprite.SetOpacity(if Some(*icon) == part { 0.7 } else { 1.0 }))
    }

    /// Puts the dock's top left corner here in the window.
    pub fn place(&self, x: i32, y: i32) -> Result<()> {
        self.dock.SetOffset(Vector3 { X: x as f32, Y: y as f32, Z: 0.0 })
    }
}

pub fn milliseconds(ms: i64) -> TimeSpan {
    TimeSpan { Duration: ms * 10_000 }
}

/// Four squares in different blues, rounded at the outer corners.
fn start_icon() -> Icon {
    const SIDE: i32 = 96;
    let mut pixels = vec![0; (SIDE * SIDE) as usize];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (near_x, near_y) = (x.min(SIDE - 1 - x), y.min(SIDE - 1 - y));
            let in_gap = near_x >= 46 || near_y >= 46;
            let in_corner = near_x < 6 && near_y < 6 && (6 - near_x).pow(2) + (6 - near_y).pow(2) > 36;
            if !in_gap && !in_corner {
                pixels[(y * SIDE + x) as usize] = match (x < SIDE / 2, y < SIDE / 2) {
                    (true, true) => 0xFF35BDF5,
                    (false, true) => 0xFF0A99E2,
                    (true, false) => 0xFF148EE0,
                    (false, false) => 0xFF0680D8,
                };
            }
        }
    }
    Icon { width: SIDE, height: SIDE, pixels }
}

/// The dock's place in its area, for a window that covers the whole area.
pub fn corner_in(area: (i32, i32, i32, i32), edge: DockEdge, along: Along, size: (i32, i32), scale: f32) -> (i32, i32) {
    let (x, y) = layout::corner(edge, along, area, size, (layout::GAP_TO_EDGE * scale).round() as i32);
    (x - area.0, y - area.1)
}
