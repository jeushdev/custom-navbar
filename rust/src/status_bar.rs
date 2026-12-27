//! A small bar that is always there, except in full screen, with the time, battery and other readings as part of the scene.
use crate::canvas::{round, Canvas};
use crate::card::{Card, Frame};
use crate::design::Theme;
use crate::dock::middle;
use crate::graphics::{Font, Graphics, Pen, Place, Style, Text, LIGHT};
use crate::layout::BORDER;
use crate::motion::Motion;
use crate::scene::DockEdge;
use crate::settings::{BarSpot, Settings};
use crate::status::Battery;
use crate::status_art as art;
use crate::view::{Facts, HOVERED};
use crate::watch;
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::RECT;

pub const CLASS: PCWSTR = w!("Dockcraft status bar");
const GAP_TO_EDGE: f32 = 8.0;
/// The minimize, maximize and close buttons of a window in the top right corner.
const WINDOW_BUTTONS: f32 = 146.0;
const ROWS: i32 = 14;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reading {
    Claude,
    Network,
    Volume,
    Battery,
    Time,
}

struct Item {
    reading: Reading,
    place: Place,
    picture: Place,
    label: Option<(Text, f32, f32)>,
}

/// What the bar looks like and where it goes.
#[derive(Clone, PartialEq)]
struct Choice {
    style: Style,
    no_scenery: bool,
    scene: Theme,
    big: bool,
    spot: BarSpot,
    area: (i32, i32, i32, i32),
    scale: f32,
}

pub struct StatusBar {
    graphics: Graphics,
    pub card: Card,
    items: Vec<Item>,
    pictures: Vec<Canvas>, // As they were drawn last.
    facts: Facts,
    choice: Option<Choice>,
    tick: i32,
    hovered: Option<usize>,
    /// Nothing moves in front of an app.
    pub is_calm: bool,
    beside_buttons: bool,
    pub press: Option<Press>,
    motion: Motion,
}

/// The mouse button is down on the bar.
pub struct Press {
    pub at: (i32, i32),
    pub item: Option<usize>,
    pub drags: bool,
}

impl StatusBar {
    pub fn new(graphics: &Graphics) -> Result<Self> {
        Ok(StatusBar {
            graphics: graphics.clone(),
            card: Card::new(graphics, CLASS, false)?,
            items: vec![],
            pictures: vec![],
            facts: Facts::default(),
            choice: None,
            tick: 0,
            hovered: None,
            is_calm: false,
            beside_buttons: false,
            press: None,
            motion: Motion::new(1.0),
        })
    }

    // Dragging. It is pulled along as if on a rubber band, like the dock.

    /// Which of its other places is this near to the mouse.
    pub fn spot_near(&self, mouse: (i32, i32), zone: f64, edge: DockEdge) -> Option<BarSpot> {
        let choice = self.choice.as_ref()?;
        [BarSpot::BottomRight, BarSpot::TopRight, BarSpot::TopMiddle]
            .into_iter()
            .filter(|spot| *spot != choice.spot && !(*spot == BarSpot::TopMiddle && edge == DockEdge::Top))
            .map(|spot| (spot, distance_to(self.place_at(spot, choice, self.card.size()), mouse)))
            .filter(|(_, distance)| *distance <= zone)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(spot, _)| spot)
    }

    pub fn hold_from(&mut self, (x, y): (i32, i32)) {
        self.motion.hold((x as f64, y as f64));
    }

    pub fn is_dragged(&self) -> bool {
        self.press.as_ref().is_some_and(|press| press.drags)
    }

    /// Lets it swing back to its place, and returns what was pressed if it wasn't dragged.
    pub fn let_go(&mut self) -> Option<usize> {
        let press = self.press.take()?;
        if press.drags {
            self.motion.let_go();
            return None;
        }
        press.item
    }

    /// Returns whether it still moves.
    pub fn step_motion(&mut self, seconds: f64, mouse: (i32, i32), animates: bool) -> Result<bool> {
        if !self.motion.is_moving() {
            return Ok(false);
        }
        if !animates {
            self.motion.finish();
        }
        self.card.move_by(self.motion.step(seconds, (mouse.0 as f64, mouse.1 as f64)))?;
        Ok(self.motion.is_moving())
    }

    /// Where it is. A dock at the top takes the middle for itself.
    pub fn spot(settings: &Settings) -> BarSpot {
        match settings.status_bar_spot {
            BarSpot::TopMiddle if settings.edge == DockEdge::Top => BarSpot::TopRight,
            spot => spot,
        }
    }

    /// Shows these facts, sized and placed as the person chose. Returns whether it takes up another place now.
    pub fn show(
        &mut self,
        facts: &Facts,
        settings: &Settings,
        scene: Theme,
        area: (i32, i32, i32, i32),
        scale: f32,
    ) -> Result<bool> {
        let choice = Choice {
            style: self.graphics.style(),
            no_scenery: settings.look.no_scenery,
            scene,
            big: settings.big_status_bar,
            spot: Self::spot(settings),
            area,
            scale,
        };
        if self.choice.as_ref() == Some(&choice) && self.facts == *facts {
            return Ok(false);
        }
        (self.choice, self.facts) = (Some(choice.clone()), facts.clone());
        let size = self.arrange_items(&choice)?;
        let moved = self.put_in_place(size)?;
        self.draw()?;
        Ok(moved)
    }

    fn put_in_place(&mut self, (width, height): (i32, i32)) -> Result<bool> {
        let Some(choice) = self.choice.clone() else { return Ok(false) };
        let place = self.place_at(choice.spot, &choice, (width, height));
        let Choice { no_scenery, scene, big, spot, scale, .. } = choice;
        let moved = place != self.card.place;
        if self.is_dragged() {
            let (from, to) = (middle(self.card.place), middle(place)); // It stays under the mouse, and springs from there.
            self.motion.set_place((0.0, 0.0), ((from.0 - to.0) as f64, (from.1 - to.1) as f64));
            self.card.move_by(self.motion.step(0.0, (0.0, 0.0)))?;
        }
        let frame = Frame {
            scene: (!no_scenery).then_some(scene),
            scale,
            rounding: if big { 1.0 } else { 9.0 / 14.0 },
            cell: cell(big, scale),
            hangs: spot != BarSpot::BottomRight,
            with_things: false,
        };
        self.card.arrange(place, frame)?;
        Ok(moved)
    }

    fn place_at(&self, spot: BarSpot, &Choice { area, scale, .. }: &Choice, (width, height): (i32, i32)) -> RECT {
        let gap = (GAP_TO_EDGE * scale).round() as i32;
        let right = area.2 - gap - width;
        let (left, top) = match spot {
            BarSpot::TopRight if self.beside_buttons => {
                (right - (WINDOW_BUTTONS * scale).round() as i32 + gap, area.1 + gap)
            }
            BarSpot::TopRight => (right, area.1 + gap),
            BarSpot::TopMiddle => (area.0 + (area.2 - area.0 - width) / 2, area.1 + gap),
            BarSpot::BottomRight => (right, area.3 - gap - height),
        };
        RECT { left, top, right: left + width, bottom: top + height }
    }

    /// The corner of the screen where windows have their buttons, if the bar would be on top of them.
    pub fn buttons_corner(&self) -> Option<RECT> {
        let Choice { spot, area, scale, .. } = self.choice.clone()?;
        let size = (12.0 * scale) as i32;
        (spot == BarSpot::TopRight).then_some(RECT {
            left: area.2 - size,
            top: area.1,
            right: area.2,
            bottom: area.1 + size,
        })
    }

    /// Makes room for the buttons of a window, or takes the corner back. Returns whether it moved.
    pub fn step_aside(&mut self, aside: bool) -> Result<bool> {
        if aside == std::mem::replace(&mut self.beside_buttons, aside) {
            return Ok(false);
        }
        self.put_in_place(self.card.size())
    }

    /// Lays out what this PC has, and returns the size of it all.
    fn arrange_items(&mut self, &Choice { big, scale, .. }: &Choice) -> Result<(i32, i32)> {
        let cell = cell(big, scale) as f32;
        let (pad_x, pad_y) = if big { (6.0, 2.0) } else { (3.0, 1.0) };
        let (item_pad, font, usual_gap) = if big { (7.0, 13.0, 7.0) } else { (4.0, 11.5, 4.0) };
        let height = (ROWS as f32 * cell + 2.0 * (pad_y + BORDER) * scale).round();
        let (left, top) = ((pad_x + BORDER) * scale, ((pad_y + BORDER) * scale).round());
        let mut at = left;
        self.items.clear();
        for reading in [Reading::Claude, Reading::Network, Reading::Volume, Reading::Battery, Reading::Time] {
            let Some(text) = self.text_of(reading, big) else { continue };
            let start = at.round();
            let (columns, rows) = size_of(reading);
            let picture = Place {
                x: (at + item_pad * scale).round(),
                y: ((height - rows as f32 * cell) / 2.0).round(),
                width: columns as f32 * cell,
                height: rows as f32 * cell,
            };
            at = picture.x + picture.width;
            let mut label = None;
            if !text.is_empty() {
                // Next to the battery there is already room, for the puddle and the charging sign.
                let on_battery = reading == Reading::Battery
                    && self.facts.battery.as_ref().is_some_and(|battery| !battery.plugged_in);
                let gap = if on_battery { 0.0 } else { usual_gap * scale };
                let text = self.graphics.text(&text, Font::Text, font * scale, 1000.0)?;
                let x = (at + gap).round();
                at = x + text.width;
                let y = ((height - text.height) / 2.0).round();
                label = Some((text, x, y));
            }
            at += item_pad * scale;
            self.items.push(Item {
                reading,
                place: Place { x: start, y: top, width: at.round() - start, height: height - 2.0 * top },
                picture,
                label,
            });
        }
        self.hovered = self.hovered.filter(|i| *i < self.items.len());
        Ok(((at + left).round() as i32, height as i32))
    }

    /// None for what this PC does not have.
    fn text_of(&self, reading: Reading, big: bool) -> Option<String> {
        let facts = &self.facts;
        let if_big = |text: String| if big { text } else { String::new() };
        Some(match reading {
            Reading::Claude if !facts.uses_claude => return None,
            Reading::Claude => {
                if_big(facts.usage.as_ref().map_or("–".into(), |_| format!("{:.0}%", facts.claude_left() * 100.0)))
            }
            Reading::Network => String::new(),
            Reading::Volume => if_big(format!("{:.0}", facts.volume? * 100.0)),
            Reading::Battery => format!("{}%", facts.battery.as_ref()?.percent),
            Reading::Time => facts.time.clone(),
        })
    }

    pub fn tip(&self, i: usize) -> Option<String> {
        let facts = &self.facts;
        Some(match self.items.get(i)?.reading {
            Reading::Claude => match facts.usage_resets_at {
                Some(resets_at) => format!(
                    "Claude: {:.0}% of the 5-hour limit left\nResets at {}",
                    facts.claude_left() * 100.0,
                    watch::local_time(resets_at)
                ),
                None => "Claude: no current reading".into(),
            },
            Reading::Network => facts.network.as_ref().map_or("No internet".into(), |network| network.name.clone()),
            Reading::Volume => format!("Volume {:.0}%\nScroll to change it", facts.volume? * 100.0),
            Reading::Battery => describe(facts.battery.as_ref()?),
            Reading::Time => format!("{}\nNotifications and calendar", watch::long_clock()),
        })
    }

    pub fn draw(&mut self) -> Result<()> {
        let Some(Choice { scene, .. }) = self.choice.clone() else { return Ok(()) };
        self.pictures = self.items.iter().map(|item| self.picture(item.reading, &scene)).collect();
        self.card.draw(|pen| self.draw_items(pen))
    }

    fn draw_items(&self, pen: &Pen) -> Result<()> {
        let Some(Choice { scale, .. }) = self.choice else { return Ok(()) };
        if let Some(item) = self.hovered.and_then(|i| self.items.get(i)) {
            pen.fill(item.place, 7.0 * scale, HOVERED)?;
        }
        for (item, picture) in self.items.iter().zip(&self.pictures) {
            pen.picture(&picture.premultiplied(), picture.width, picture.height, item.picture, true)?;
            if let Some((text, x, y)) = &item.label {
                pen.text(text, *x, *y, LIGHT)?;
            }
        }
        Ok(())
    }

    fn picture(&self, reading: Reading, scene: &Theme) -> Canvas {
        let (facts, tick) = (&self.facts, self.tick);
        let (columns, rows) = size_of(reading);
        let mut on = Canvas::new(columns, rows);
        match reading {
            Reading::Claude => art::glow(&mut on, scene, 0, 12, facts.claude_left(), tick),
            Reading::Network => {
                art::signal(&mut on, scene, 12, facts.network.as_ref().map_or(0, |network| network.bars.min(4)) as i32)
            }
            Reading::Volume => art::volume(&mut on, scene, 11, round(facts.volume.unwrap_or(0.0) * 100.0), tick),
            Reading::Battery => {
                if let Some(battery) = &facts.battery {
                    art::battery(&mut on, scene, 0, 13, battery.percent as f64 / 100.0, battery.plugged_in, tick);
                }
            }
            Reading::Time => {
                art::sky(&mut on, watch::hour(), 5);
                for (x, y) in [(0, 0), (columns - 1, 0), (0, rows - 1), (columns - 1, rows - 1)] {
                    on.erase(x, y);
                }
            }
        }
        on
    }

    /// Lets the pictures move on by one step.
    pub fn step(&mut self) -> Result<()> {
        self.tick += 1;
        let Some(Choice { scene, .. }) = self.choice.clone() else { return Ok(()) };
        let mut changed: Option<Place> = None; // Around all that changed, to send it at once.
        for i in 0..self.items.len().min(self.pictures.len()) {
            let picture = self.picture(self.items[i].reading, &scene);
            if picture != self.pictures[i] {
                self.pictures[i] = picture;
                let place = self.items[i].picture;
                changed = Some(changed.map_or(place, |other| other.with(place)));
            }
        }
        changed.map_or(Ok(()), |place| self.card.draw_part(place, |pen| self.draw_items(pen)))
    }

    /// Which reading is at this place on the bar, in pixels.
    pub fn item_at(&self, x: i32, y: i32) -> Option<usize> {
        self.items.iter().position(|item| item.place.contains(x as f32, y as f32))
    }

    pub fn reading(&self, i: usize) -> Option<Reading> {
        self.items.get(i).map(|item| item.reading)
    }

    pub fn count(&self) -> usize {
        self.items.len()
    }

    /// Where a reading is on the screen.
    pub fn place_of(&self, i: usize) -> Option<RECT> {
        let (at, bar) = (self.items.get(i)?.place, self.card.place);
        let (left, top) = (bar.left + at.x as i32, bar.top + at.y as i32);
        Some(RECT { left, top, right: left + at.width as i32, bottom: top + at.height as i32 })
    }

    pub fn hover(&mut self, i: Option<usize>) -> Result<()> {
        if i == std::mem::replace(&mut self.hovered, i) {
            return Ok(());
        }
        self.draw()
    }
}

fn distance_to(place: RECT, (x, y): (i32, i32)) -> f64 {
    let past = |at: i32, from: i32, to: i32| (from - at).max(at - to).max(0) as f64;
    past(x, place.left, place.right).hypot(past(y, place.top, place.bottom))
}

/// Rounded down to whole pixels of the screen, so the bar stays slim.
fn cell(big: bool, scale: f32) -> i32 {
    ((if big { 3.0 } else { 2.0 } * scale) as i32).max(1)
}

/// The size of a picture, in art pixels.
fn size_of(reading: Reading) -> (i32, i32) {
    match reading {
        Reading::Claude => (10, ROWS),
        Reading::Network => (15, ROWS),
        Reading::Volume => (14, ROWS),
        Reading::Battery => (18, ROWS),
        Reading::Time => (18, 10),
    }
}

pub fn describe(battery: &Battery) -> String {
    let left = match battery.minutes_left {
        _ if battery.plugged_in => ", plugged in".into(),
        Some(minutes) if minutes >= 60 => format!(", about {} h {} min left", minutes / 60, minutes % 60),
        Some(minutes) => format!(", about {minutes} min left"),
        None => String::new(),
    };
    format!("Battery {}%{left}", battery.percent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_how_long_the_battery_lasts() {
        let battery =
            |plugged_in, minutes_left| describe(&Battery { percent: 45, plugged_in, saver_on: false, minutes_left });
        assert_eq!(battery(true, Some(90)), "Battery 45%, plugged in");
        assert_eq!(battery(false, Some(95)), "Battery 45%, about 1 h 35 min left");
        assert_eq!(battery(false, Some(20)), "Battery 45%, about 20 min left");
        assert_eq!(battery(false, None), "Battery 45%");
    }

    #[test]
    fn makes_way_for_a_dock_at_the_top() {
        let mut settings = Settings::default();
        settings.status_bar_spot = BarSpot::TopMiddle;
        assert_eq!(StatusBar::spot(&settings), BarSpot::TopMiddle);
        settings.edge = DockEdge::Top;
        assert_eq!(StatusBar::spot(&settings), BarSpot::TopRight);
    }

    #[test]
    fn uses_whole_pixels_at_any_scaling() {
        assert_eq!(
            [1.0, 1.25, 1.5, 2.0].map(|scale| (cell(false, scale), cell(true, scale))),
            [(2, 3), (2, 3), (3, 4), (4, 6)]
        );
    }
}
