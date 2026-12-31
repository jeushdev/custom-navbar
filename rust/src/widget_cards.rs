//! What is on each desktop widget and where, in units from the widget's top left corner.
use crate::canvas::Canvas;
use crate::dates;
use crate::graphics::{Place, LIGHT};
use crate::status::Battery;
use crate::widget_art::{self as art, Load, Look, Mood, Sky, EDGE_HEIGHT, WIDE};
use crate::widget_state::{Kind, State};

/// How many units a pixel of the art is wide.
pub const PIXEL: f32 = 3.0;
pub const WIDTH: f32 = 73.0 * PIXEL;
const LEFT: f32 = 5.0 * PIXEL;
const INSIDE: f32 = WIDE as f32 * PIXEL;
const ART_TOP: f32 = 36.0;
const BOTTOM: f32 = 14.0;
const FAINT: u32 = 0xB4F2F2F5;
const ON_WOOD: u32 = 0xFF2B1A10;
pub const TEXT: f32 = 13.0;
const SMALL_TEXT: f32 = 12.0;
pub const MOST_TASKS: usize = 12;
pub const MOST_HABITS: usize = 5;

/// What a click does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Previous,
    PlayOrPause,
    Next,
    Shake,
    StartOrPause,
    Pet,
    Task(usize),
    Habit(usize),
    Months(i64),
    ThisMonth,
    Later {
        months: i64,
        days: i64,
    },
    Type(Field),
    /// 5 minutes less or more, for -1 and 1.
    Minutes(i64),
    RemoveTask(usize),
    RemoveDone,
    Menu,
    Hide,
}

/// What can be typed in.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Field {
    Town,
    Task(usize),
    NewTask,
    Habit(usize),
    NewHabit,
    Countdown,
    Note,
    Minutes,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Middle,
    Right,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Piece {
    /// Cut off with dots where the place ends.
    Text {
        text: String,
        place: Place,
        size: f32,
        bold: bool,
        color: u32,
        align: Align,
    },
    /// A button with a text or a symbol. Nothing happens without a what.
    Button {
        text: String,
        place: Place,
        symbol: bool,
        what: Option<What>,
    },
    /// A symbol that stays faint until the mouse is on the widget.
    Tool {
        symbol: &'static str,
        place: Place,
        what: What,
    },
    Tick {
        x: f32,
        y: f32,
        on: bool,
    },
    /// Takes clicks.
    Area {
        place: Place,
        what: What,
    },
    /// Can be typed in. The note goes on over several lines.
    Typing {
        field: Field,
        place: Place,
        size: f32,
        bold: bool,
        color: u32,
        text: String,
        hint: &'static str,
    },
}

/// A picture and what it depends on.
#[derive(Clone, PartialEq, Debug)]
pub enum Art {
    Music { song: f64, playing: bool },
    Weather { sky: Option<Sky>, shaking: i32 },
    Focus { done: f64, running: bool },
    Usage { left: f64 },
    Buddy(Mood),
    Habit(Vec<i32>),
    Calendar { rows: i32, over: std::ops::Range<i32>, today: Option<i32>, marked: Option<i32> },
    Note { height: i32 },
    ThisPc(Load),
    Countdown { way: f64 },
}

impl Art {
    pub fn height(&self) -> i32 {
        match self {
            Art::Music { .. } => 16,
            Art::Weather { .. } => art::WEATHER_HEIGHT,
            Art::Focus { .. } => 32,
            Art::Usage { .. } | Art::ThisPc(_) => 34,
            Art::Buddy(_) | Art::Countdown { .. } => 26,
            Art::Habit(_) => 14,
            Art::Calendar { rows, .. } => rows * art::DAY,
            Art::Note { height } => *height,
        }
    }

    pub fn draw(&self, on: &mut Canvas, look: &Look) {
        match self {
            Art::Music { song, playing } => art::music(on, look, *song, *playing),
            Art::Weather { sky, shaking } => art::weather(on, look, *sky, *shaking),
            Art::Focus { done, running } => art::focus(on, look, *done, *running),
            Art::Usage { left } => art::claude(on, look, *left),
            Art::Buddy(mood) => art::buddy(on, look, *mood),
            Art::Habit(streaks) => art::habit(on, look, streaks),
            Art::Calendar { over, today, marked, .. } => art::calendar(on, look, over.clone(), *today, *marked),
            Art::Note { .. } => art::note(on, look),
            Art::ThisPc(load) => art::this_pc(on, look, *load),
            Art::Countdown { way } => art::countdown(on, look, *way),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// From 0 to 1.
    pub at: f64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Weather {
    pub sky: Sky,
    pub name: &'static str,
    pub now: f64,
    pub high: f64,
    pub low: f64,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Report {
    #[default]
    Unknown,
    Looking,
    NoSuchTown(String),
    Offline,
    Known(Weather),
}

/// What is not saved: readings, and what goes on right now.
#[derive(Clone, Default, Debug)]
pub struct Live {
    pub today: i64,
    pub hour: f64,
    /// In seconds since 1970.
    pub now: i64,
    pub song: Option<Song>,
    pub load: Load,
    pub battery: Option<Battery>,
    /// Used percent, and when it starts over.
    pub usage: Option<(f64, i64)>,
    pub weather: Report,
    /// The month that the calendar shows, counted from this one.
    pub months: i64,
    /// Which side of the buddy the mouse is on.
    pub looks: i32,
    pub hop: i32,
    pub shaking: i32,
    /// The height of the text on the note, in units.
    pub note_height: f32,
    pub typing: Option<Field>,
}

pub struct Card {
    pub height: f32,
    pub pieces: Vec<Piece>,
    /// With the left and top of each.
    pub art: Vec<(f32, f32, Art)>,
}

fn text(text: impl Into<String>, y: f32, size: f32) -> Piece {
    Piece::Text {
        text: text.into(),
        place: Place { x: LEFT, y, width: INSIDE, height: size * 1.4 },
        size,
        bold: false,
        color: LIGHT,
        align: Align::Left,
    }
}

impl Piece {
    fn bold(mut self) -> Self {
        if let Piece::Text { bold, .. } = &mut self {
            *bold = true;
        }
        self
    }

    fn colored(mut self, new: u32) -> Self {
        if let Piece::Text { color, .. } = &mut self {
            *color = new;
        }
        self
    }

    fn to(mut self, new: Align) -> Self {
        if let Piece::Text { align, .. } = &mut self {
            *align = new;
        }
        self
    }

    fn within(mut self, x: f32, width: f32) -> Self {
        if let Piece::Text { place, .. } = &mut self {
            (place.x, place.width) = (x, width);
        }
        self
    }
}

fn button(label: &str, right: f32, y: f32, width: f32, what: What) -> Piece {
    Piece::Button {
        text: label.into(),
        place: Place { x: right - width, y, width, height: 30.0 },
        symbol: false,
        what: Some(what),
    }
}

fn symbol(symbol: &str, x: f32, y: f32, side: f32, what: Option<What>) -> Piece {
    Piece::Button { text: symbol.into(), place: Place { x, y, width: side, height: side }, symbol: true, what }
}

pub fn count_of_days(days: i64) -> String {
    if days == 1 {
        "1 day".into()
    } else {
        format!("{days} days")
    }
}

const BACK: &str = "\u{E76B}";
const FORTH: &str = "\u{E76C}";
const CROSS: &str = "\u{E711}";
const MORE: &str = "\u{E712}";
const RIGHT: f32 = LEFT + INSIDE;
const TOOL: f32 = 20.0;

fn tool(symbol: &'static str, x: f32, y: f32, what: What) -> Piece {
    Piece::Tool { symbol, place: Place { x, y, width: TOOL, height: TOOL }, what }
}

pub fn card(kind: Kind, state: &State, live: &Live) -> Card {
    let mut card = content(kind, state, live);
    // The same for all of them, beside the title.
    card.pieces.push(tool(MORE, RIGHT - 2.0 * TOOL, 11.0, What::Menu));
    card.pieces.push(tool(CROSS, RIGHT - TOOL, 11.0, What::Hide));
    card
}

fn content(kind: Kind, state: &State, live: &Live) -> Card {
    let title = |name: &str| text(name, 12.0, 14.0).bold();
    let mut pieces = vec![title(kind.name())];
    let whole = |art: &Art| Place { x: LEFT, y: ART_TOP, width: INSIDE, height: art.height() as f32 * PIXEL };
    let below = |art: &Art| ART_TOP + art.height() as f32 * PIXEL + 5.0;
    let one = |art: Art| vec![(LEFT, ART_TOP, art)];
    match kind {
        Kind::Music => {
            let art = Art::Music {
                song: live.song.as_ref().map_or(0.0, |song| song.at),
                playing: live.song.as_ref().is_some_and(|song| song.playing),
            };
            let y = below(&art);
            let (name, artist, on) = match &live.song {
                Some(song) => (song.title.as_str(), song.artist.as_str(), song.playing),
                None => ("Nothing is playing", "Start a song in any player", false),
            };
            pieces.push(text(name, y, TEXT));
            pieces.push(text(artist, y + 18.0, SMALL_TEXT).colored(FAINT));
            let can = |what| live.song.as_ref().map(|_| what);
            let (middle, y) = (WIDTH / 2.0, y + 42.0);
            pieces.push(symbol("\u{E892}", middle - 55.0, y, 30.0, can(What::Previous)));
            pieces.push(symbol(
                if on { "\u{E769}" } else { "\u{E768}" },
                middle - 15.0,
                y,
                30.0,
                can(What::PlayOrPause),
            ));
            pieces.push(symbol("\u{E893}", middle + 25.0, y, 30.0, can(What::Next)));
            if live.song.is_some() {
                pieces.push(Piece::Area { place: whole(&art), what: What::PlayOrPause });
            }
            Card { height: y + 30.0 + BOTTOM, pieces, art: one(art) }
        }
        Kind::Weather => {
            let known = if let Report::Known(weather) = &live.weather { Some(weather) } else { None };
            let art = Art::Weather { sky: known.map(|weather| weather.sky), shaking: live.shaking };
            let y = below(&art);
            pieces.push(Piece::Area { place: whole(&art), what: What::Shake });
            if let Some(town) = state.town.as_ref().filter(|_| live.typing != Some(Field::Town)) {
                let (degrees, name, range) = match (&live.weather, known) {
                    (_, Some(weather)) => (
                        format!("{:.0}°", weather.now),
                        weather.name,
                        format!("{:.0}° to {:.0}°", weather.low, weather.high),
                    ),
                    (Report::Offline, _) => ("–".into(), "No connection", "Trying again soon".into()),
                    _ => ("–".into(), "Looking outside", String::new()),
                };
                pieces.push(text(degrees, y, 24.0).bold());
                pieces.push(text(name, y, TEXT).to(Align::Right));
                pieces.push(text(range, y + 17.0, SMALL_TEXT).colored(FAINT).to(Align::Right));
                pieces.push(text(format!("{} · Open-Meteo.com", town.name), y + 38.0, 11.0).colored(FAINT));
            } else {
                let (note, more) = match &live.weather {
                    Report::Looking => ("Looking for that town".into(), ""),
                    Report::NoSuchTown(name) => (format!("No town called {name}"), "Try another spelling"),
                    Report::Offline => ("No connection".into(), "Press Enter to try again"),
                    _ => ("The town is looked up at".into(), "Open-Meteo.com, only if you type one"),
                };
                pieces.push(typing(Field::Town, y, String::new(), "Type your town"));
                pieces.push(text(note, y + 24.0, 11.0).colored(FAINT));
                pieces.push(text(more, y + 38.0, 11.0).colored(FAINT));
            }
            Card { height: y + 54.0 + BOTTOM, pieces, art: one(art) }
        }
        Kind::Focus => {
            let (left, running) = (state.focus.left(live.now), state.focus.ends_at.is_some());
            let art = Art::Focus { done: state.focus.done(live.now), running };
            let y = below(&art);
            let place = Place { x: LEFT + TOOL - 4.0, y, width: 82.0, height: 32.0 };
            if live.typing == Some(Field::Minutes) {
                pieces.push(Piece::Typing {
                    field: Field::Minutes,
                    place: Place { y: y + 4.0, width: 42.0, height: 23.0, ..place },
                    size: TEXT,
                    bold: false,
                    color: LIGHT,
                    text: String::new(),
                    hint: "",
                });
                pieces.push(text("minutes", y + 6.0, SMALL_TEXT).within(place.x + 48.0, 60.0).colored(FAINT));
            } else {
                let time = if left == 0 { "Built!".into() } else { format!("{:02}:{:02}", left / 60, left % 60) };
                pieces.push(text(time, y - 1.0, 24.0).bold().within(place.x, place.width).to(Align::Middle));
                pieces.push(Piece::Area { place, what: What::Type(Field::Minutes) });
                if !running {
                    pieces.push(tool(BACK, LEFT - 5.0, y + 6.0, What::Minutes(-1)));
                    pieces.push(tool(FORTH, place.x + place.width, y + 6.0, What::Minutes(1)));
                }
            }
            pieces.push(button(
                if left == 0 {
                    "Again"
                } else if running {
                    "Pause"
                } else {
                    "Start"
                },
                RIGHT,
                y + 2.0,
                62.0,
                What::StartOrPause,
            ));
            Card { height: y + 32.0 + BOTTOM, pieces, art: one(art) }
        }
        Kind::Usage => {
            let left = live.usage.map(|(used, _)| (100.0 - used).clamp(0.0, 100.0));
            let art = Art::Usage { left: left.unwrap_or(100.0) / 100.0 };
            let y = below(&art);
            match (left, live.usage) {
                (Some(left), Some((_, resets_at))) => {
                    let minutes = (resets_at - live.now).max(0) / 60;
                    pieces.push(text(format!("{left:.0}% left"), y, 20.0).bold());
                    let time = if minutes >= 60 {
                        format!("{}h {}m", minutes / 60, minutes % 60)
                    } else {
                        format!("{minutes}m")
                    };
                    pieces.push(text(format!("Resets in {time}"), y + 28.0, SMALL_TEXT).colored(FAINT));
                }
                _ => {
                    pieces.push(text("No reading yet", y + 4.0, TEXT));
                    pieces.push(text("Claude Code sends one as you use it", y + 28.0, 11.0).colored(FAINT));
                }
            }
            Card { height: y + 46.0 + BOTTOM, pieces, art: one(art) }
        }
        Kind::Buddy => {
            let asleep = !(6.0..22.0).contains(&live.hour) && live.hop == 0;
            let art = Art::Buddy(Mood { asleep, looks: live.looks, hop: live.hop });
            let y = below(&art);
            let worried = live.battery.as_ref().is_some_and(|battery| battery.percent < 20 && !battery.plugged_in);
            let says = if live.hop > 0 {
                "Happy!"
            } else if worried {
                "Worried about the battery"
            } else if asleep {
                "Fast asleep. Shh."
            } else {
                "Following your mouse"
            };
            pieces.push(text(says, y, TEXT));
            pieces.push(Piece::Area { place: whole(&art), what: What::Pet });
            Card { height: y + 18.0 + BOTTOM, pieces, art: one(art) }
        }
        Kind::Tasks => {
            const ROW: f32 = 28.0;
            let mut y = ART_TOP;
            for (i, task) in state.tasks.iter().enumerate() {
                pieces.push(Piece::Tick { x: LEFT, y: y + 6.0, on: task.done });
                if live.typing == Some(Field::Task(i)) {
                    pieces.push(typing_at(Field::Task(i), LEFT + 24.0, y + 2.0, task.name.clone(), ""));
                } else {
                    pieces.push(Piece::Area {
                        place: Place { x: LEFT, y, width: INSIDE - TOOL, height: ROW },
                        what: What::Task(i),
                    });
                    pieces.push(
                        text(task.name.clone(), y + 5.0, TEXT)
                            .within(LEFT + 24.0, INSIDE - 28.0 - TOOL)
                            .colored(if task.done { FAINT } else { LIGHT }),
                    );
                    pieces.push(tool(CROSS, RIGHT - TOOL, y + 4.0, What::RemoveTask(i)));
                }
                y += ROW;
            }
            if state.tasks.len() < MOST_TASKS {
                pieces.push(Piece::Text {
                    text: "+".into(),
                    place: Place { x: LEFT, y: y + 3.0, width: 15.0, height: 20.0 },
                    size: 15.0,
                    bold: false,
                    color: FAINT,
                    align: Align::Middle,
                });
                pieces.push(typing_at(Field::NewTask, LEFT + 24.0, y + 2.0, String::new(), "Add a task"));
                y += ROW;
            } else {
                pieces.push(text("The list is full. Remove one to add", y + 5.0, 11.0).colored(FAINT));
                y += ROW;
            }
            if state.tasks.iter().any(|task| task.done) {
                pieces.push(button("Remove finished", LEFT + 112.0, y + 3.0, 112.0, What::RemoveDone));
                y += 36.0;
            }
            Card { height: y + 8.0, pieces, art: vec![] }
        }
        Kind::Habits => {
            let (mut y, mut art) = (ART_TOP, vec![]);
            for (i, habit) in state.habits.iter().enumerate() {
                let streaks = habit.streaks(live.today);
                let streak = *streaks.last().unwrap_or(&0);
                if live.typing == Some(Field::Habit(i)) {
                    pieces.push(typing(Field::Habit(i), y - 3.0, habit.name.clone(), ""));
                } else {
                    pieces.push(Piece::Area {
                        place: Place { x: LEFT, y, width: INSIDE, height: 60.0 },
                        what: What::Habit(i),
                    });
                    pieces.push(text(habit.name.clone(), y, SMALL_TEXT).within(LEFT, INSIDE - 85.0));
                    let says = if streak == 0 { "Not yet today".into() } else { count_of_days(streak as i64) };
                    pieces.push(text(says, y, SMALL_TEXT).within(RIGHT - 85.0, 85.0).colored(FAINT).to(Align::Right));
                }
                art.push((LEFT, y + 18.0, Art::Habit(streaks)));
                y += 66.0;
            }
            if live.typing == Some(Field::NewHabit) || state.habits.is_empty() {
                pieces.push(typing(Field::NewHabit, y, String::new(), "Add a habit"));
                y += 30.0;
            }
            Card { height: y + 8.0, pieces, art }
        }
        Kind::Calendar => {
            const CELL: f32 = art::DAY as f32 * PIXEL;
            const GRID: f32 = 54.0;
            let (year, month, _) = dates::date_of(dates::months_later(live.today, live.months));
            let first = dates::day_number(year, month, 1);
            let length = dates::months_later(first, 1) - first;
            let start = dates::first_weekday();
            let before = (dates::weekday(first) - start).rem_euclid(7);
            let cell = |day: i64| (first..first + length).contains(&day).then(|| (day - first + before) as i32);
            let rows = ((before + length + 6) / 7) as i32;
            pieces = vec![text(dates::month_and_year(first), 12.5, 13.0).bold().within(LEFT, INSIDE - 84.0)];
            pieces.push(Piece::Area {
                place: Place { x: LEFT, y: 10.0, width: INSIDE - 84.0, height: 22.0 },
                what: What::ThisMonth,
            });
            pieces.push(symbol(BACK, RIGHT - 82.0, 11.0, TOOL, Some(What::Months(-1))));
            pieces.push(symbol(FORTH, RIGHT - 62.0, 11.0, TOOL, Some(What::Months(1))));
            for i in 0..7 {
                pieces.push(
                    text(dates::weekday_name((start + i) % 7), 37.0, 10.0)
                        .within(LEFT + i as f32 * CELL, CELL)
                        .colored(FAINT)
                        .to(Align::Middle),
                );
            }
            for day in first..first + length {
                let cell = day - first + before;
                let number = text((day - first + 1).to_string(), GRID - 3.0 + (cell / 7) as f32 * CELL, 11.0);
                let color = if day < live.today { FAINT } else { LIGHT };
                pieces.push(number.within(LEFT + (cell % 7) as f32 * CELL, CELL).colored(color).to(Align::Middle));
            }
            let over = before as i32..(live.today - first).clamp(0, length) as i32 + before as i32;
            let art = Art::Calendar {
                rows,
                over,
                today: cell(live.today),
                marked: state.is_shown(Kind::Countdown).then(|| cell(state.countdown(live.today).day)).flatten(),
            };
            Card { height: GRID + rows as f32 * CELL + 10.0, pieces, art: vec![(LEFT, GRID, art)] }
        }
        Kind::Note => {
            const ABOVE: f32 = (art::NOTE_ABOVE + 4) as f32 * PIXEL;
            let height = ((ABOVE + live.note_height + 15.0) / PIXEL).ceil().max(36.0) as i32;
            let inside = Place {
                x: LEFT + 13.0,
                y: 32.0 + ABOVE,
                width: INSIDE - 26.0,
                height: height as f32 * PIXEL - ABOVE - 12.0,
            };
            pieces.push(Piece::Typing {
                field: Field::Note,
                place: inside,
                size: 14.0,
                bold: true,
                color: ON_WOOD,
                text: state.note.clone(),
                hint: "Write something here",
            });
            Card { height: 32.0 + height as f32 * PIXEL + 12.0, pieces, art: vec![(LEFT, 32.0, Art::Note { height })] }
        }
        Kind::ThisPc => {
            let art = Art::ThisPc(live.load);
            let y = below(&art);
            let percent = |part: f64| format!("{:.0}%", part * 100.0);
            pieces.push(text(format!("Processor {}", percent(live.load.processor)), y, TEXT));
            pieces.push(text(format!("Memory {}", percent(live.load.memory)), y, TEXT).to(Align::Right));
            Card { height: y + 18.0 + BOTTOM, pieces, art: one(art) }
        }
        Kind::Countdown => {
            let countdown = state.countdown(live.today);
            let left = countdown.day - live.today;
            let art = Art::Countdown { way: 1.0 - left as f64 / 30.0 };
            let y = below(&art);
            let says = match left {
                0 => "Today!".into(),
                1.. => count_of_days(left),
                _ => format!("{} ago", count_of_days(-left)),
            };
            pieces.push(Piece::Typing {
                field: Field::Countdown,
                place: Place { x: LEFT, y, width: INSIDE - 92.0, height: 22.0 },
                size: TEXT,
                bold: false,
                color: LIGHT,
                text: countdown.name,
                hint: "Name it",
            });
            pieces.push(text(says, y - 1.0, 15.0).bold().within(RIGHT - 90.0, 90.0).to(Align::Right));
            let y = y + 28.0;
            let step = |months, days| Some(What::Later { months, days });
            pieces.push(symbol("\u{E892}", LEFT, y, 24.0, step(-1, 0)));
            pieces.push(symbol(BACK, LEFT + 26.0, y, 24.0, step(0, -1)));
            pieces.push(
                text(dates::short_date(countdown.day), y + 3.0, SMALL_TEXT)
                    .within(LEFT + 50.0, INSIDE - 100.0)
                    .to(Align::Middle),
            );
            pieces.push(symbol(FORTH, RIGHT - 50.0, y, 24.0, step(0, 1)));
            pieces.push(symbol("\u{E893}", RIGHT - 24.0, y, 24.0, step(1, 0)));
            Card { height: y + 24.0 + BOTTOM, pieces, art: one(art) }
        }
    }
}

fn typing(field: Field, y: f32, text: String, hint: &'static str) -> Piece {
    typing_at(field, LEFT, y, text, hint)
}

fn typing_at(field: Field, x: f32, y: f32, text: String, hint: &'static str) -> Piece {
    Piece::Typing {
        field,
        place: Place { x, y, width: LEFT + INSIDE - x, height: 23.0 },
        size: TEXT,
        bold: false,
        color: LIGHT,
        text,
        hint,
    }
}

impl Card {
    /// What is at this point.
    pub fn at(&self, x: f32, y: f32) -> Option<What> {
        // Buttons lie on top of larger areas.
        self.pieces
            .iter()
            .rev()
            .find_map(|piece| match piece {
                Piece::Button { place, what, .. } if place.contains(x, y) => *what,
                Piece::Tool { place, what, .. } if place.contains(x, y) => Some(*what),
                Piece::Typing { place, field, .. } if place.contains(x, y) => Some(What::Type(*field)),
                _ => None,
            })
            .or_else(|| {
                self.pieces.iter().find_map(|piece| match piece {
                    Piece::Area { place, what } if place.contains(x, y) => Some(*what),
                    _ => None,
                })
            })
    }

    /// Where a click has to go for this.
    pub fn place_of(&self, wanted: What) -> Option<Place> {
        self.pieces.iter().find_map(|piece| match piece {
            Piece::Button { place, what: Some(what), .. }
            | Piece::Tool { place, what, .. }
            | Piece::Area { place, what }
                if *what == wanted =>
            {
                Some(*place)
            }
            Piece::Typing { place, field, .. } if What::Type(*field) == wanted => Some(*place),
            _ => None,
        })
    }
}

/// The size of the scenery on top of a widget, in art pixels.
pub const EDGE_SIZE: (i32, i32) = ((WIDTH / PIXEL) as i32, EDGE_HEIGHT);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dates::day_number;

    fn live() -> Live {
        Live { today: day_number(2026, 12, 27), hour: 10.0, now: 1_000_000, ..Live::default() }
    }

    #[test]
    fn everything_stays_on_its_card() {
        let mut state = State { note: "Hi".into(), ..State::default() };
        state.tasks = (0..MOST_TASKS)
            .map(|i| crate::widget_state::Task { name: format!("Task {i}"), done: i % 2 == 0 })
            .collect();
        for kind in Kind::ALL {
            let card = card(kind, &state, &live());
            let ends = card
                .pieces
                .iter()
                .map(|piece| match piece {
                    Piece::Text { place, .. }
                    | Piece::Button { place, .. }
                    | Piece::Tool { place, .. }
                    | Piece::Area { place, .. }
                    | Piece::Typing { place, .. } => (place.x + place.width, place.y + place.height),
                    Piece::Tick { x, y, .. } => (x + 15.0, y + 15.0),
                })
                .chain(card.art.iter().map(|(x, y, art)| (x + INSIDE, y + art.height() as f32 * PIXEL)));
            for (right, bottom) in ends {
                assert!(
                    right <= WIDTH - LEFT + 0.1 && bottom <= card.height,
                    "{kind:?}: {right}, {bottom} of {}",
                    card.height
                );
            }
        }
    }

    #[test]
    fn buttons_answer_where_they_are() {
        let state = State { shown: vec![], ..State::default() };
        let song = Some(Song { title: "A".into(), artist: "B".into(), playing: true, at: 0.5 });
        let live = Live { song, ..live() };
        for (kind, what) in [
            (Kind::Music, What::Next),
            (Kind::Focus, What::StartOrPause),
            (Kind::Focus, What::Minutes(1)),
            (Kind::Focus, What::Type(Field::Minutes)),
            (Kind::Calendar, What::Hide),
            (Kind::Tasks, What::Menu),
            (Kind::Calendar, What::Months(1)),
            (Kind::Countdown, What::Later { months: 0, days: 1 }),
            (Kind::Tasks, What::Type(Field::NewTask)),
        ] {
            let card = card(kind, &state, &live);
            let place = card.place_of(what).unwrap();
            assert_eq!(card.at(place.x + place.width / 2.0, place.y + place.height / 2.0), Some(what));
        }
        let nothing = card(Kind::Music, &state, &Live { song: None, ..live });
        assert_eq!(nothing.place_of(What::PlayOrPause), None);
    }

    #[test]
    fn the_calendar_knows_the_days_that_are_over() {
        let find = |months| {
            let state = State { countdown: None, ..State::default() };
            let card = card(
                Kind::Calendar,
                &State { shown: vec![crate::widget_state::Shown { kind: Kind::Countdown, spot: None }], ..state },
                &Live { months, ..live() },
            );
            let Art::Calendar { rows, over, today, marked } = card.art[0].2.clone() else { panic!() };
            (rows, over.len(), today.is_some(), marked.is_some())
        };
        let (rows, over, today, marked) = find(0);
        assert!((5..=6).contains(&rows));
        assert_eq!((over, today, marked), (26, true, false));
        let (_, over, today, marked) = find(1);
        assert_eq!((over, today, marked), (0, false, true));
        assert_eq!(find(-1).1, 30);
    }
}
