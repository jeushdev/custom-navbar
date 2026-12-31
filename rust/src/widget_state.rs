//! What the desktop widgets remember: which ones show and where, and everything the person typed or ticked.
use crate::dates::{date_of, day_number};
use crate::look::Size;
use crate::saved;
use crate::widget_art::HABIT_DAYS;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The number of each also decides what grows on it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind {
    Music,
    Weather,
    Focus,
    Usage,
    Buddy,
    Tasks,
    Habits,
    Calendar,
    Note,
    ThisPc,
    Countdown,
}

impl Kind {
    pub const ALL: [Kind; 11] = [
        Kind::Music,
        Kind::Focus,
        Kind::Buddy,
        Kind::Weather,
        Kind::Habits,
        Kind::Calendar,
        Kind::ThisPc,
        Kind::Countdown,
        Kind::Tasks,
        Kind::Usage,
        Kind::Note,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Music => "Music",
            Kind::Weather => "Weather",
            Kind::Focus => "Focus timer",
            Kind::Usage => "Claude usage",
            Kind::Buddy => "Buddy",
            Kind::Tasks => "To do",
            Kind::Habits => "Habits",
            Kind::Calendar => "Calendar",
            Kind::Note => "Note",
            Kind::ThisPc => "This PC",
            Kind::Countdown => "Countdown",
        }
    }
}

/// How far a widget's corner is from the nearest corner of the screen, in units, so that it stays there on another screen.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Spot {
    pub from_right: bool,
    pub from_bottom: bool,
    pub x: f32,
    pub y: f32,
}

impl Spot {
    /// For a widget at this place in an area. Everything is in pixels.
    pub fn of((left, top): (i32, i32), size: (i32, i32), area: (i32, i32), unit: f32) -> Self {
        let far = (area.0 - left - size.0, area.1 - top - size.1);
        let (from_right, from_bottom) = (far.0 < left, far.1 < top);
        Spot {
            from_right,
            from_bottom,
            x: if from_right { far.0 } else { left } as f32 / unit,
            y: if from_bottom { far.1 } else { top } as f32 / unit,
        }
    }

    /// The left and top in the area. All of the widget stays on it, if it fits.
    pub fn place(&self, size: (i32, i32), area: (i32, i32), unit: f32) -> (i32, i32) {
        let at = |from_end: bool, distance: f32, size: i32, area: i32| {
            let distance = (distance * unit).round() as i32;
            (if from_end { area - size - distance } else { distance }).min(area - size).max(0)
        };
        (at(self.from_right, self.x, size.0, area.0), at(self.from_bottom, self.y, size.1, area.1))
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Shown {
    pub kind: Kind,
    /// None until it has found a free place.
    pub spot: Option<Spot>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Task {
    pub name: String,
    pub done: bool,
}

/// With the days on which it was done, in order.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Habit {
    pub name: String,
    pub days: Vec<i64>,
}

impl Habit {
    pub fn toggle(&mut self, day: i64) {
        match self.days.binary_search(&day) {
            Ok(i) => {
                self.days.remove(i);
            }
            Err(i) => self.days.insert(i, day),
        }
    }

    /// How many days in a row there were up to each of the last days, today last.
    pub fn streaks(&self, today: i64) -> Vec<i32> {
        (today - HABIT_DAYS as i64 + 1..=today)
            .map(|day| (0..).take_while(|back| self.days.binary_search(&(day - back)).is_ok()).count() as i32)
            .collect()
    }
}

/// The time runs by the clock, so it goes on while the dock is closed. Times are in seconds since 1970.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Focus {
    pub minutes: i64,
    pub ends_at: Option<i64>,
    pub left: i64,
}

impl Focus {
    pub fn new(minutes: i64) -> Self {
        Focus { minutes, ends_at: None, left: minutes * 60 }
    }

    /// As long as the person wishes, up to three hours.
    pub fn of(minutes: i64) -> Self {
        Focus::new(minutes.clamp(1, 180))
    }

    /// 5 minutes less or more, and single ones below that.
    pub fn step(&self, more: bool) -> Self {
        Focus::of(match (self.minutes, more) {
            (..5, true) => 5,
            (_, true) => self.minutes + 5,
            (..=5, false) => self.minutes - 1,
            (_, false) => self.minutes - 5,
        })
    }

    /// The seconds left.
    pub fn left(&self, now: i64) -> i64 {
        self.ends_at.map_or(self.left, |end| end - now).clamp(0, self.minutes * 60)
    }

    pub fn done(&self, now: i64) -> f64 {
        1.0 - self.left(now) as f64 / (self.minutes * 60) as f64
    }

    pub fn start_or_pause(&mut self, now: i64) {
        let left = self.left(now);
        *self = match self.ends_at {
            Some(_) if left > 0 => Focus { ends_at: None, left, ..*self },
            _ => {
                let left = if left == 0 { self.minutes * 60 } else { left };
                Focus { ends_at: Some(now + left), left, ..*self }
            }
        };
    }

    /// Whether the time has just run out. It then stays at zero.
    pub fn has_ended(&mut self, now: i64) -> bool {
        let ended = self.ends_at.is_some_and(|end| end <= now);
        if ended {
            (self.ends_at, self.left) = (None, 0);
        }
        ended
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Town {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Countdown {
    pub name: String,
    pub day: i64,
}

impl Countdown {
    /// Nothing personal to start with: the next New Year.
    pub fn usual(today: i64) -> Self {
        Countdown { name: "New Year".into(), day: day_number(date_of(today).0 + 1, 1, 1) }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// The later ones lie on top.
    pub shown: Vec<Shown>,
    /// Those that are hidden go back to their place.
    pub spots: Vec<(Kind, Spot)>,
    pub movement: bool,
    /// There are no small ones.
    pub size: Size,
    /// Where they were in the other sizes.
    pub arranged: Vec<(Size, Vec<(Kind, Spot)>)>,
    pub focus: Focus,
    pub tasks: Vec<Task>,
    pub habits: Vec<Habit>,
    /// None until the person chooses one.
    pub countdown: Option<Countdown>,
    pub note: String,
    /// None until the person types one. Without it, nothing is asked on the internet.
    pub town: Option<Town>,
}

impl Default for State {
    fn default() -> Self {
        let habit = |name: &str| Habit { name: name.into(), days: vec![] };
        State {
            shown: [Kind::Music, Kind::Focus, Kind::Buddy].map(|kind| Shown { kind, spot: None }).to_vec(),
            spots: vec![],
            movement: true,
            size: Size::Normal,
            arranged: vec![],
            focus: Focus::new(25),
            tasks: vec![],
            habits: vec![habit("Drink water"), habit("Read"), habit("Walk")],
            countdown: None,
            note: String::new(),
            town: None,
        }
    }
}

impl State {
    pub fn load(file: &Path) -> Self {
        saved::load(file)
    }

    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        saved::save(self, file)
    }

    pub fn is_shown(&self, kind: Kind) -> bool {
        self.shown.iter().any(|shown| shown.kind == kind)
    }

    pub fn toggle(&mut self, kind: Kind) {
        if let Some(i) = self.shown.iter().position(|shown| shown.kind == kind) {
            self.spots.retain(|(known, _)| *known != kind);
            self.spots.extend(self.shown.remove(i).spot.map(|spot| (kind, spot)));
        } else {
            let spot = self.spots.iter().find(|(known, _)| *known == kind).map(|(_, spot)| *spot);
            self.shown.push(Shown { kind, spot });
        }
    }

    /// Each size keeps its own places, so that trying out a larger one leaves the others as they were.
    pub fn change_size(&mut self, size: Size) {
        let now = self.shown.iter().filter_map(|shown| Some((shown.kind, shown.spot?))).collect();
        self.arranged.retain(|(known, _)| *known != self.size);
        self.arranged.push((self.size, now));
        self.size = size;
        let Some((_, before)) = self.arranged.iter().find(|(known, _)| *known == size) else { return };
        for shown in &mut self.shown {
            if let Some((_, spot)) = before.iter().find(|(kind, _)| *kind == shown.kind) {
                shown.spot = Some(*spot);
            }
        }
    }

    pub fn countdown(&self, today: i64) -> Countdown {
        self.countdown.clone().unwrap_or_else(|| Countdown::usual(today))
    }
}

/// Whether two places on the screen have a part in common.
pub fn overlap(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3
}

/// A free place for a new widget: down the right side first, then the next column to the left. Places are left, top,
/// width and height in pixels.
pub fn free_place(size: (i32, i32), taken: &[(i32, i32, i32, i32)], area: (i32, i32), unit: f32) -> (i32, i32) {
    let px = |units: f32| (units * unit).round() as i32;
    let (side, above, between) = (px(24.0), px(96.0), px(20.0)); // The scenery needs room above each.
    let bottom = area.1 - px(110.0);
    let scenery = px(54.0);
    let mut left = area.0 - side - size.0;
    while left >= 0 {
        let mut top = above;
        while top + size.1 <= bottom {
            let hit = taken.iter().find(|(x, y, width, height)| {
                left < x + width + between
                    && x - between < left + size.0
                    && top - scenery < y + height + between
                    && y - scenery < top + size.1 + between
            });
            let Some(hit) = hit else { return (left, top) };
            top = hit.1 + hit.3 + between + scenery;
        }
        left -= size.0 + between;
    }
    ((area.0 - size.0) / 2, above) // A full screen. The person can move it.
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_distance_to_the_nearest_corner() {
        let spot = Spot::of((1500, 700), (300, 200), (1920, 1000), 2.0);
        assert_eq!(spot, Spot { from_right: true, from_bottom: true, x: 60.0, y: 50.0 });
        assert_eq!(spot.place((300, 200), (1920, 1000), 2.0), (1500, 700));
        assert_eq!(spot.place((300, 200), (2560, 1400), 2.0), (2140, 1100));
        assert_eq!(spot.place((300, 200), (320, 210), 2.0), (0, 0), "it stays on a small screen");
    }

    #[test]
    fn focus_can_be_as_long_as_the_person_wishes() {
        let steps = |from: i64, more| Focus::of(from).step(more).minutes;
        assert_eq!((steps(25, true), steps(25, false), steps(5, false), steps(3, true)), (30, 20, 4, 5));
        assert_eq!((steps(1, false), steps(180, true), Focus::of(999).left), (1, 180, 180 * 60));
    }

    #[test]
    fn each_size_keeps_its_places() {
        let spot = |x: f32| Some(Spot { from_right: true, from_bottom: false, x, y: 9.0 });
        let mut state = State::default();
        state.shown[0].spot = spot(1.0);
        state.change_size(Size::Large);
        assert_eq!(state.shown[0].spot, spot(1.0), "it starts from the old place");
        state.shown[0].spot = spot(2.0);
        state.change_size(Size::Normal);
        assert_eq!((state.size, state.shown[0].spot), (Size::Normal, spot(1.0)));
        state.change_size(Size::Large);
        assert_eq!((state.shown[0].spot, state.arranged.len()), (spot(2.0), 2));
    }

    #[test]
    fn focus_goes_by_the_clock() {
        let mut focus = Focus::new(25);
        focus.start_or_pause(1000);
        assert_eq!((focus.left(1000), focus.left(1060)), (1500, 1440));
        focus.start_or_pause(1060);
        assert_eq!((focus.left(9000), focus.has_ended(9000)), (1440, false));
        focus.start_or_pause(9000);
        assert!(!focus.has_ended(10_439) && focus.has_ended(10_440) && !focus.has_ended(10_441));
        assert_eq!(focus.done(10_441), 1.0);
        focus.start_or_pause(20_000);
        assert_eq!(focus.left(20_000), 1500, "it starts again");
    }

    #[test]
    fn counts_the_days_in_a_row() {
        let mut habit = Habit { name: "Walk".into(), days: vec![90, 91, 97, 98, 100] };
        assert_eq!(habit.streaks(100), [0, 0, 0, 1, 2, 0, 1]);
        habit.toggle(99);
        assert_eq!(habit.streaks(100), [0, 0, 0, 1, 2, 3, 4]);
        habit.toggle(100);
        assert_eq!(habit.streaks(100).last(), Some(&0));
    }

    #[test]
    fn new_widgets_do_not_lie_on_others() {
        let mut taken: Vec<(i32, i32, i32, i32)> = vec![];
        for _ in 0..8 {
            let (left, top) = free_place((219, 180), &taken, (1920, 1032), 1.0);
            assert!(taken.iter().all(|(x, y, width, height)| left >= x + width
                || left + 219 <= *x
                || top >= y + height
                || top + 180 <= *y));
            taken.push((left, top, 219, 180));
        }
        assert_eq!(taken[0], (1677, 96, 219, 180));
    }

    #[test]
    fn hidden_widgets_go_back_to_their_place_and_files_load_again() {
        let mut state = State::default();
        let spot = Spot { from_right: true, from_bottom: false, x: 5.0, y: 9.5 };
        state.shown[1].spot = Some(spot);
        state.toggle(Kind::Focus);
        assert!(!state.is_shown(Kind::Focus));
        state.toggle(Kind::Focus);
        assert_eq!(state.shown.last(), Some(&Shown { kind: Kind::Focus, spot: Some(spot) }));

        let folder = std::env::temp_dir().join(format!("dockcraft-widgets-{}", std::process::id()));
        let file = folder.join("widgets.json");
        state.note = "Water the plants.\nCall \u{1F600}".into();
        state.save(&file).unwrap();
        assert_eq!(State::load(&file), state);
        std::fs::write(&file, "{ broken").unwrap();
        assert_eq!(State::load(&file), State::default());
        assert_eq!(std::fs::read_to_string(folder.join("widgets.unreadable.json")).unwrap(), "{ broken");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
