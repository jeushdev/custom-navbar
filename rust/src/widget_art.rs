//! The pictures of the desktop widgets. Each shows what it is about as something that lives in the scene. The tick counts
//! up while things may move.
use crate::canvas::{noise, round, Canvas, Rows};
use crate::design::{Design, Theme};
use crate::own_widgets as own;
use crate::scene::SceneKind::{self, *};
use std::cell::Cell;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// How wide all pictures inside a widget are.
pub const WIDE: i32 = 63;

/// What every picture depends on. It notes whether a picture asked for the tick or the hour, so one that did not can stay as it is.
pub struct Look {
    scene: SceneKind,
    /// Drawn in place of the scene.
    own: Option<Arc<Design>>,
    tick: i32,
    hour: f64,
    asked: Cell<(bool, bool)>,
}

/// What a picture was made from: the scene, and the tick and the hour if it asked for them.
pub type Seen = (Theme, Option<i32>, Option<f64>);

impl Look {
    pub fn new(theme: impl Into<Theme>, tick: i32, hour: f64) -> Self {
        let (scene, own) = match theme.into() {
            Theme::Ready(kind) => (kind, None),
            Theme::Own(design) => (Snow, Some(design)),
        };
        Look { scene, own, tick, hour, asked: Cell::default() }
    }

    fn theme(&self) -> Theme {
        self.own.clone().map_or(Theme::Ready(self.scene), Theme::Own)
    }

    pub fn tick(&self) -> i32 {
        self.asked.set((true, self.asked.get().1));
        self.tick
    }

    fn hour(&self) -> f64 {
        self.asked.set((self.asked.get().0, true));
        self.hour
    }

    /// What the pictures drawn since the last call have asked for.
    pub fn seen(&self) -> Seen {
        let (tick, hour) = self.asked.take();
        (self.theme(), tick.then_some(self.tick), hour.then_some(self.hour))
    }

    /// Whether a picture that saw this would look the same now.
    pub fn is_like(&self, (theme, tick, hour): &Seen) -> bool {
        *theme == self.theme() && tick.is_none_or(|tick| tick == self.tick) && hour.is_none_or(|hour| hour == self.hour)
    }

    fn pick<T>(&self, snow: T, grass: T, cherry: T) -> T {
        match self.scene {
            Snow => snow,
            Grass => grass,
            CherryBlossom => cherry,
        }
    }

    fn is_day(&self) -> bool {
        (6.0..18.5).contains(&self.hour())
    }

    fn sky(&self) -> [u32; 3] {
        match self.hour() {
            hour if !(5.0..20.0).contains(&hour) => [0xff1d2447, 0xff2c3560, 0xff454a7c],
            hour if hour < 8.0 => [0xff6b6fa8, 0xffc98fa9, 0xfff3c39b],
            hour if hour < 17.0 => [0xff4a90cf, 0xff79b3de, 0xffb9dcec],
            _ => [0xff4d4a86, 0xffb56d8d, 0xfff0a37c],
        }
    }

    fn t(&self) -> f64 {
        self.tick() as f64
    }
}

const PINE: &Rows = &[
    "....w....",
    "...wee...",
    "..weeee..",
    "...eee...",
    "..wweee..",
    ".weeeeee.",
    "...eee...",
    ".wweeeee.",
    "weeeeeeee",
    "....b....",
];
const FLOWER: &Rows = &[".r.", "ryr", ".r.", ".G.", "GG."];
const MUSHROOM: &Rows = &[".rrr.", "rwrrr", "rrrwr", "..c..", "..c.."];
const LANTERN: &Rows = &["...T...", "..TTT..", ".TTTTT.", "..tyt..", "..tyt..", ".TTTTT.", "...t...", "..ttt.."];
const BUNNY: &Rows = &[".c.c....", ".c.c....", ".cccc...", "ckccc...", ".cccccc.", ".ccccccw", ".cc..cc."];
const GATE: &Rows = &[
    "r..........r",
    "rrrrrrrrrrrr",
    ".RRRRRRRRRR.",
    "..rR....rR..",
    ".rrrrrrrrrr.",
    "..rR....rR..",
    "..rR....rR..",
    "..rR....rR..",
    "..rR....rR..",
    "..kk....kk..",
];
const BIG_GATE: &Rows = &[
    "r..............r",
    "rrrrrrrrrrrrrrrr",
    ".RRRRRRRRRRRRRR.",
    "...rR.....rR....",
    "..rrrrrrrrrrrr..",
    "...rR.....rR....",
    "...rR.....rR....",
    "...rR.....rR....",
    "...rR.....rR....",
    "...rR.....rR....",
    "...rR.....rR....",
    "...rR.....rR....",
];
const HEART: &Rows = &["r.r", "rrr", ".r."];
/// The small snowman, bunny and bird.
const SMALL: [&Rows; 3] = [
    &[".kk.", ".ww.", ".wo.", "wwww", "wwws"],
    &["..c.c.", "..c.c.", "..cckc", "wccccc", ".c..c."],
    &["..pp..", ".opkp.", "qpppp.", ".ppp..", "..b..."],
];
/// What grows for a finished task.
const GROWN: [&Rows; 3] = [
    &["...w...", "..wee..", ".weeee.", "..eee..", ".weeee.", "weeeeee", "...b..."],
    FLOWER,
    &["..pp..", ".pqppp", "pppqpp", ".pppq.", "..bb..", "..b..."],
];
/// The penguin, bunny and crane.
const BUDDIES: [&Rows; 3] = [
    &[
        "...kkkkk...",
        "..kkkkkkk..",
        "..kwwkwwk..",
        "..kwwwwwk..",
        "..kwwoowk..",
        ".kkkwwwkkk.",
        "kkkwwwwwkkk",
        "kk.wwwww.kk",
        ".k.wwwww.k.",
        "...wwwww...",
        "...oo.oo...",
    ],
    &[
        "..cc...cc..",
        "..cp...cp..",
        "..cp...cp..",
        "..ccccccc..",
        ".ccccccccc.",
        ".ccccccccc.",
        ".cccpkpccc.",
        "..ccccccc..",
        ".cccwwwccc.",
        ".cccwwwccc.",
        ".cc.....cc.",
    ],
    &[
        "...wwwww...",
        "..wwwwwww..",
        ".wwwwwwwww.",
        ".wwwwwwwww.",
        ".wwwwkwwww.",
        "kwwwwwwwwwk",
        "kkwwwwwwwkk",
        ".kwwwwwwwk.",
        "..wwwwwww..",
        "...wwwww...",
        "....k.k....",
    ],
];

fn index(scene: SceneKind) -> usize {
    match scene {
        Snow => 0,
        Grass => 1,
        CherryBlossom => 2,
    }
}

fn tree(on: &mut Canvas, x: i32, y: i32, height: i32, radius: i32) {
    for j in 0..height {
        on.dot(x + j / 5, y - j, b'a');
        on.dot(x + 1 + j / 5, y - j, b'B');
    }
    let wide = radius as f64;
    on.blossom(x - radius + 1, y - height, wide - 2.0);
    on.blossom(x + radius + 1, y - height + 1, wide - 2.0);
    on.blossom(x + 1, y - height - 2, wide);
}

/// The sun by day and the moon by night, crossing this part of the picture.
fn sun_or_moon(on: &mut Canvas, look: &Look, (left, top): (i32, i32), (width, height): (i32, i32), size: i32) {
    let day = look.is_day();
    let across = if day { (look.hour() - 6.0) / 12.5 } else { ((look.hour() + 5.5) % 24.0) / 11.5 };
    let x = left + round(1.0 + across * (width - size - 2) as f64);
    let y = top + round(height as f64 * 0.62 - (across * PI).sin() * height as f64 * 0.5);
    let (size, middle) = (size as f64, (size - 1) as f64 / 2.0);
    for j in 0..size as i32 {
        for i in 0..size as i32 {
            let (dx, dy) = (i as f64 - middle, j as f64 - middle);
            let shadow = (dx - size * 0.35).powi(2) + (dy + size * 0.15).powi(2) <= (size * 0.42).powi(2);
            if dx * dx + dy * dy <= size * size / 4.0 && (day || !shadow) {
                on.dot(x + i, y + j, if day { b'y' } else { b'c' });
            }
        }
    }
}

/// Ground with gentle waves, with its highest line around this row.
fn ground(on: &mut Canvas, look: &Look, y: i32, deep: i32) {
    for x in 0..on.width {
        let top = y + round(0.7 * (x as f64 / 7.0).sin());
        on.fill(x, top, look.pick(b'w', b'g', b'p'), 1, deep);
        on.dot(x, top + 1, look.pick(b's', b'G', b'q'));
        on.fill(x, top + 2, look.pick(b's', b'd', b'G'), 1, deep);
    }
}

fn flame(on: &mut Canvas, look: &Look, x: f64, bottom: i32, height: f64, wide: f64) {
    for j in 0..height.ceil() as i32 {
        let up = j as f64 / height;
        let half = (wide * (1.0 - up) * (0.75 + 0.6 * (up * 3.1).sin())).max(0.5);
        let sway = (look.t() * 0.7 + j as f64 * 0.8).sin() * up * 1.3;
        let mut i = (-half).ceil();
        while i <= half {
            on.dot(
                x + i + sway,
                bottom - j,
                if i.abs() < half * 0.45 && up < 0.55 {
                    b'w'
                } else if i.abs() < half * 0.75 && up < 0.75 {
                    b'y'
                } else {
                    b'o'
                },
            );
            i += 1.0;
        }
    }
}

fn halo(on: &mut Canvas, (x, y): (f64, i32), radius: i32, color: u32) {
    for j in -radius..=radius {
        let half = ((radius * radius - j * j) as f64).sqrt();
        on.blend(x - half, y + j, color, round(half * 2.0), 1);
    }
}

// The scenery on a widget's top edge.

pub const EDGE_ABOVE: i32 = 18;
pub const EDGE_HEIGHT: i32 = EDGE_ABOVE + 5;

/// Snow, grass or petals along the top edge, which is on row EDGE_ABOVE. Finished tasks grow on it, and otherwise it has
/// other things for each variant. It goes from nothing to all of it as growth goes from 0 to 1.
pub fn edge(on: &mut Canvas, theme: &Theme, tasks: Option<usize>, variant: i32, growth: f64) {
    let scene = match theme {
        Theme::Ready(kind) => *kind,
        Theme::Own(design) => return own::edge(on, design, tasks, variant, growth),
    };
    const ICICLES: [i32; 13] = [0, 0, 1, 2, 1, 0, 0, 0, 1, 0, 0, 0, 0];
    const STEPS: [i32; 10] = [2, 4, 4, 2, 2, 4, 2, 2, 5, 2];
    let (width, edge) = (on.width, EDGE_ABOVE);
    let part = |start: f64, done: f64| {
        let part = ((growth - start) / (done - start)).clamp(0.0, 1.0);
        part * part * (3.0 - 2.0 * part)
    };
    let rise = part(0.0, 0.6);
    let mut surface = vec![edge; width as usize];
    for x in 0..width {
        let (from_end, at) = (x.min(width - 1 - x), x as f64);
        let mut up_to = |full: i32| {
            surface[x as usize] = edge + 1 - round((edge + 1 - full) as f64 * rise);
            surface[x as usize]
        };
        match scene {
            Snow => {
                let drift = (3.0 * (1.0 - (width - 12 - x).abs() as f64 / 14.0)).max(0.0);
                let top = round((edge - 2) as f64 - 1.2 * (at / 9.0).sin() - 0.8 * (at / 4.0 + 2.0).sin() - drift)
                    .min(edge - 1);
                let top = up_to(
                    top + match from_end {
                        0 => 4,
                        1 => 2,
                        2 => 1,
                        _ => 0,
                    },
                );
                let below =
                    if from_end < 3 { 0 } else { round(ICICLES[x as usize % ICICLES.len()] as f64 * part(0.6, 1.0)) };
                for y in top..=edge + below {
                    on.dot(
                        x,
                        y,
                        if y > edge {
                            b'i'
                        } else if y == edge {
                            b's'
                        } else {
                            b'w'
                        },
                    );
                }
            }
            Grass if from_end < 2 => (),
            Grass => {
                let top = up_to(edge + 1 - STEPS[(x >> 3) as usize % STEPS.len()]);
                for y in top..=edge + 1 {
                    on.dot(
                        x,
                        y,
                        if y == top {
                            b'g'
                        } else if y == top + 1 {
                            b'G'
                        } else if (x * 5 + y * 3) % 7 != 0 {
                            b'd'
                        } else {
                            b'D'
                        },
                    );
                }
                if x * 13 % 7 == 0 && rise == 1.0 {
                    on.fill(x, top - 1 - x % 2, b'g', 1, 1 + x % 2);
                }
            }
            CherryBlossom => {
                let top = up_to(edge - (from_end >> 1).min(round(3.0 * (0.6 + 0.4 * (at / 11.0).sin()))));
                for y in top..=edge {
                    on.dot(
                        x,
                        y,
                        if y > top + 1 {
                            b'G'
                        } else if noise(x, y) % 5 == 0 {
                            b'l'
                        } else if y == top {
                            b'p'
                        } else {
                            b'q'
                        },
                    );
                }
                if noise(x, 5) % 9 == 0 && rise == 1.0 {
                    on.dot(x, edge + 1 + noise(x, 6) % 2, b'p');
                }
            }
        }
    }

    let under = |x: i32| surface.get(x as usize).copied().unwrap_or(edge);
    let grown = part(0.4, 1.0);
    let mut stand =
        |rows: &Rows, x: i32, bottom: i32| on.sprite(&rows[..round(rows.len() as f64 * grown) as usize], x, bottom);
    let kind = index(scene);
    if let Some(tasks) = tasks {
        for x in (0..tasks as i32).map(|i| 6 + i * 11).take_while(|x| x + 7 <= width) {
            stand(GROWN[kind], x, under(x + 3) - (scene != Snow) as i32);
        }
        return;
    }
    let first = [width - 16, 8, round(width as f64 * 0.62), round(width as f64 * 0.3)][variant as usize % 4];
    let second = (first + round(width as f64 * 0.5)) % (width - 14) + 3;
    if scene != CherryBlossom {
        let things: [&Rows; 4] =
            if scene == Snow { [PINE, SMALL[0], PINE, GROWN[0]] } else { [BUNNY, MUSHROOM, FLOWER, BUNNY] };
        let sink = if scene == Snow { 1 } else { -1 };
        stand(things[variant as usize % 4], first, under(first + 4) + sink);
        if variant % 2 == 0 {
            stand(if scene == Snow { GROWN[0] } else { FLOWER }, second, under(second + 2) + sink);
        }
        return;
    }
    if variant % 2 == 1 {
        stand(SMALL[2], second, under(second + 2) - 1);
    }
    if variant % 3 == 1 {
        stand(LANTERN, first, under(first + 3) + 1);
    } else {
        let (height, radius) = ((5 + variant % 3) as f64 * grown, (3 + variant % 3) as f64 * grown);
        tree(on, first + 4, under(first + 4), round(height), round(radius));
    }
}

// Music.

/// The snowman, bunny or bird walks along the song, which is this far from 0 to 1.
pub fn music(on: &mut Canvas, look: &Look, song: f64, playing: bool) {
    if let Some(design) = &look.own {
        return own::music(on, design, look, song, playing);
    }
    let at = round(song.clamp(0.0, 1.0) * 55.0);
    for x in 0..WIDE {
        let done = x < at + 2;
        match look.scene {
            Snow => {
                on.dot(x, 13, b'w');
                on.fill(x, 14, b's', 1, 2);
                if done && x % 3 == 0 {
                    on.fill(x, 13, b'i', 2, 1);
                } // Footprints.
            }
            Grass => {
                on.dot(x, 13, b'g');
                on.fill(x, 14, b'd', 1, 2);
                if done && x % 7 == 2 {
                    on.sprite(&FLOWER[..4], x - 1, 12);
                }
            }
            CherryBlossom => {
                on.fill(x, 13, b'b', 1, 2);
                if done && x % 6 == 1 {
                    on.blossom(x, 12, 2.0);
                } else if x % 6 == 1 {
                    on.dot(x, 12, b'Q');
                }
            }
        }
    }
    let step = (playing && look.tick() % 6 < 3) as i32;
    on.sprite(SMALL[index(look.scene)], at, 12 - step - (look.scene == CherryBlossom) as i32);
    if playing {
        for i in 0..2 {
            let up = (look.t() / 2.0 + i as f64 * 7.0) % 14.0;
            let x = (at + 7 + i * 3) as f64 + up * 0.3;
            on.fill(x, 7.0 - up * 0.5, b'y', 2, 1);
            on.fill(x + 1.0, 5.0 - up * 0.5, b'y', 1, 2);
        }
    }
}

// Focus.

/// An igloo, a mushroom house or a pagoda that goes up block by block.
pub fn focus(on: &mut Canvas, look: &Look, done: f64, running: bool) {
    if let Some(design) = &look.own {
        return own::focus(on, design, look, done, running);
    }
    let mut whole = Canvas::new(40, 26);
    match look.scene {
        Snow => igloo(&mut whole),
        Grass => mushroom_house(&mut whole),
        CherryBlossom => pagoda(&mut whole),
    }
    let mut blocks = vec![];
    for y in (0..26).rev() {
        for i in 0..40 {
            let x = if (25 - y) % 2 != 0 { 39 - i } else { i }; // Back and forth, as if someone lays them.
            let pixel = whole.pixels[(y * 40 + x) as usize];
            if pixel != 0 {
                blocks.push((17 + x, 2 + y, pixel));
            }
        }
    }
    ground(on, look, 28, 4);
    let laid = (blocks.len() as f64 * done.clamp(0.0, 1.0)) as usize;
    for (i, (x, y, color)) in blocks.iter().enumerate() {
        on.blend(*x, *y, if i < laid { *color } else { 0x33f6f8fc }, 1, 1);
    }
    let works = running && done < 1.0;
    on.sprite(SMALL[index(look.scene)], 8, 28 - (works && look.tick() % 8 < 4) as i32);
    if works {
        if let Some((x, y, _)) = blocks.get(laid) {
            on.dot(*x, y - 1, b'y');
        }
    }
}

fn igloo(on: &mut Canvas) {
    for j in 0..18 {
        let half = ((289 - (17 - j) * (17 - j)) as f64).max(0.0).sqrt();
        for i in -round(half)..=half as i32 {
            let gap = j % 4 == 3 || (i + 40 + (j >> 2) % 2 * 4) % 8 == 0;
            on.dot(
                20 + i,
                8 + j,
                if gap {
                    b'i'
                } else if i as f64 > half * 0.45 {
                    b's'
                } else {
                    b'w'
                },
            );
        }
    }
    for j in 0..9 {
        on.fill(16 - (j > 1) as i32, 17 + j, b's', if j > 1 { 10 } else { 8 }, 1);
    }
    for j in 0..7 {
        on.fill(17, 19 + j, b'k', if j > 0 { 6 } else { 5 }, 1);
    }
    on.fill(20, 1, b'b', 1, 8);
    on.fill(21, 1, b'r', 5, 3);
}

fn mushroom_house(on: &mut Canvas) {
    on.fill(13, 13, b'c', 14, 13);
    on.blend(24, 13, 0xffd9c9ae, 3, 13);
    for (j, half) in [5, 8, 10, 12, 13, 14, 15, 16, 16, 16, 15, 13].into_iter().enumerate() {
        on.fill(20 - half, 2 + j as i32, if j > 9 { b'R' } else { b'r' }, half * 2, 1);
    }
    for (x, y, wide, high) in [(12, 5, 4, 3), (22, 4, 5, 3), (28, 9, 4, 3), (7, 10, 3, 2), (18, 9, 3, 2)] {
        on.fill(x, y, b'w', wide, high);
    }
    on.fill(17, 18, b'd', 6, 8);
    on.dot(21, 22, b'y');
    on.fill(14, 16, b'y', 2, 3);
    on.fill(25, 16, b'y', 2, 3);
    on.fill(28, 0, b't', 3, 4);
    on.fill(9, 24, b'g', 4, 2);
    on.fill(28, 23, b'g', 5, 3);
}

fn pagoda(on: &mut Canvas) {
    for (y, wide) in [(25, 18), (17, 14), (9, 10)] {
        let left = 20 - wide / 2;
        on.fill(left + 1, y - 4, b'c', wide - 2, 5);
        for i in (1..wide - 2).step_by(4) {
            on.fill(left + 1 + i, y - 3, b'k', 2, 3);
        }
        on.fill(left - 3, y - 6, b'R', wide + 6, 2);
        on.fill(left - 1, y - 7, b'r', wide + 2, 1);
        on.fill(left - 5, y - 7, b'r', 2, 1);
        on.fill(20 + wide / 2 + 3, y - 7, b'r', 2, 1);
    }
    on.fill(17, 1, b'R', 6, 2);
    on.fill(20, 0, b'y', 1, 2);
    on.fill(18, 21, b'b', 4, 5);
}

// Buddy.

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mood {
    pub asleep: bool,
    /// Which side it looks at: -1, 0 or 1.
    pub looks: i32,
    /// Counts down from 18 while it jumps for joy.
    pub hop: i32,
}

pub fn buddy(on: &mut Canvas, look: &Look, mood: Mood) {
    if let Some(design) = &look.own {
        return own::buddy(on, design, look, mood);
    }
    let kind = index(look.scene);
    ground(on, look, 23, 4);
    match look.scene {
        Snow => {
            on.sprite(PINE, 49, 23);
            on.sprite(PINE, 41, 24);
            on.fill(4, 18, b'i', 14, 5);
            on.fill(5, 17, b'w', 12, 1);
            on.fill(8, 20, b'k', 6, 3);
            on.fill(9, 19, b'k', 4, 1);
        }
        Grass => {
            on.sprite(MUSHROOM, 47, 23);
            on.sprite(FLOWER, 55, 23);
            on.sprite(FLOWER, 8, 23);
            on.sprite(FLOWER, 13, 24);
        }
        CherryBlossom => {
            tree(on, 51, 23, 8, 6);
            on.sprite(LANTERN, 7, 23);
        }
    }
    let (x, y) = (26, 23 - if mood.hop > 0 { round((mood.hop as f64 / 3.0).sin().abs() * 7.0) } else { 0 });
    on.sprite(BUDDIES[kind], x, y);
    let (eyes_y, closed) = (y - 10 + [2, 5, 3][kind], mood.asleep || look.tick() % 34 < 2);
    for eye in [3, [6, 7, 7][kind]] {
        if look.scene == Snow {
            on.fill(x + eye, eyes_y, b'w', 2, 1);
            if closed {
                on.fill(x + eye, eyes_y + 1, b'k', 2, 1);
            } else {
                on.dot(x + eye + (mood.looks > 0) as i32, eyes_y, b'k');
            }
        } else if closed {
            on.fill(x + eye - 1, eyes_y, if look.scene == Grass { b'd' } else { b'k' }, 2, 1);
        } else {
            on.dot(x + eye + mood.looks, eyes_y, b'k');
        }
    }
    if mood.hop > 0 {
        on.sprite(HEART, x + 4, y - 13 + (mood.hop >> 3));
    } else if mood.asleep {
        for i in 0..3 {
            let up = (look.t() / 3.0 + i as f64 * 7.0) % 21.0;
            on.fill((x + 12) as f64 + up / 3.0, (y - 9) as f64 - up / 2.0, b'w', if up > 10.0 { 2 } else { 1 }, 1);
        }
    }
}

// Weather.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sky {
    Clear,
    Cloudy,
    Rain,
    Storm,
    Snow,
}

pub const WEATHER_HEIGHT: i32 = 44;

/// A snow globe, a jar or a moon window with the weather in it. Shaking counts down after a click.
pub fn weather(on: &mut Canvas, look: &Look, sky: Option<Sky>, shaking: i32) {
    const HIGH: i32 = WEATHER_HEIGHT;
    let (center_x, center_y, t) = (31, 20, look.t());
    let in_jar = look.scene == Grass;
    let inside = |x: i32, y: i32| {
        if in_jar {
            x > 14 && x < 48 && y > 6 && y < 40 && !(!(17..=45).contains(&x) && !(9..=37).contains(&y))
        } else {
            (x - center_x).pow(2) + (y - center_y).pow(2) <= 18 * 18
        }
    };
    let mut view = Canvas::new(WIDE, HIGH);
    let colors = match sky {
        None | Some(Sky::Clear) => look.sky(),
        Some(Sky::Storm) => [0xff2b3047, 0xff3b4260, 0xff525a78],
        _ if look.is_day() => [0xff7e93a8, 0xff9db0c0, 0xffb9c8d2],
        _ => [0xff2a3048, 0xff3d4664, 0xff545e7e],
    };
    for (i, color) in colors.into_iter().enumerate() {
        view.blend(0, i as i32 * 14, color, WIDE, 20);
    }
    if matches!(sky, None | Some(Sky::Clear)) {
        sun_or_moon(&mut view, look, (center_x - 17, 4), (34, 26), 9);
    }
    let flashes = sky == Some(Sky::Storm) && look.tick() % 46 < 3;
    if flashes {
        view.blend(0, 0, 0x60dfe6ff, WIDE, HIGH);
    }

    let snowy = sky == Some(Sky::Snow) || look.scene == Snow;
    for x in (0..WIDE).filter(|_| look.own.is_none()) {
        let y = 31 + round(1.5 * (x as f64 / 6.0).sin());
        view.fill(x, y, if snowy { b'w' } else { look.pick(b'w', b'g', b'p') }, 1, 2);
        view.fill(x, y + 2, if snowy { b's' } else { look.pick(b's', b'd', b'G') }, 1, 12);
    }
    match look.scene {
        _ if look.own.is_some() => look.own.iter().for_each(|design| own::in_globe(&mut view, design, 34)),
        Snow => {
            view.sprite(PINE, 18, 31);
            view.fill(31, 23, b'd', 11, 9);
            view.fill(33, 26, if look.is_day() { b'i' } else { b'y' }, 3, 3);
            view.fill(38, 26, b'D', 2, 6);
            for j in 0..5 {
                view.fill(30.0 + j as f64 * 1.4, 22 - j, b'w', round(13.0 - j as f64 * 2.6), 1);
            }
        }
        Grass => {
            view.sprite(BUNNY, 32, 31);
            view.sprite(MUSHROOM, 20, 31);
            view.sprite(FLOWER, 27, 32);
            view.sprite(FLOWER, 42, 31);
        }
        CherryBlossom => {
            view.sprite(GATE, 28, 33);
            tree(&mut view, 21, 32, 6, 5);
        }
    }
    let stormy = sky == Some(Sky::Storm);
    if !matches!(sky, None | Some(Sky::Clear)) {
        for (start, y, wide) in [(0, 8, 15), (19, 5, 12), (33, 10, 13)] {
            let x = (start as f64 + t / 9.0) % 46.0 + 6.0;
            let ink = if stormy {
                b'T'
            } else if sky == Some(Sky::Cloudy) {
                b'w'
            } else {
                b't'
            };
            view.fill(x, y, ink, wide, 3);
            view.fill(x + 2.0, y - 2, ink, wide - 6, 2);
            view.fill(x + 5.0, y - 3, ink, 4, 1);
            view.blend(x + 1.0, y + 3, if stormy { 0xff555d68 } else { 0xff8a95a2 }, wide - 2, 1);
        }
    }
    if stormy || sky == Some(Sky::Rain) {
        for i in 0..if stormy { 34 } else { 20 } {
            let y = (noise(i, 1) + look.tick() * 3) % 26;
            let slant = if stormy { y as f64 * 0.5 } else { 0.0 };
            view.fill(((noise(i, 2) % WIDE + WIDE) as f64 - slant) % WIDE as f64, 9 + y, b'i', 1, 2);
        }
    }
    if sky == Some(Sky::Snow) || shaking > 0 {
        for i in 0..if shaking > 0 { 46 } else { 26 } {
            let y = ((noise(i, 1) % 28) as f64 + t * (0.5 + (i % 3) as f64 * 0.2)) % 28.0;
            let x = ((noise(i, 2) % WIDE) as f64 + (t / 8.0 + i as f64).sin() * 2.0).rem_euclid(WIDE as f64);
            view.dot(x, 5.0 + y, if look.scene == CherryBlossom && sky != Some(Sky::Snow) { b'p' } else { b'w' });
        }
    }
    if flashes {
        let mut x = 30;
        for y in 10..28 {
            view.fill(x, y, b'y', 2, 1);
            x += [-1, -1, 2, 0, 1][y as usize % 5];
        }
    }

    let sway = if shaking > 0 { round((t * 2.0).sin() * 2.0) } else { 0 };
    for y in 0..HIGH {
        for x in 0..WIDE {
            if inside(x, y) {
                on.blend(x + sway, y, view.pixels[(y * WIDE + x) as usize], 1, 1);
            } else if inside(x - 1, y) || inside(x + 1, y) || inside(x, y - 1) || inside(x, y + 1) {
                if look.scene == CherryBlossom {
                    on.dot(x + sway, y, b'b');
                } else {
                    on.blend(x + sway, y, 0xccd9e8f5, 1, 1);
                }
            }
        }
    }
    match look.scene {
        Snow => {
            on.fill(18, 38, b'D', 27, 2);
            on.fill(16, 40, b'd', 31, 3);
            on.fill(16, 40, b'a', 31, 1);
            on.fill(28, 41, b'y', 7, 1);
            look.own.iter().for_each(|design| own::under_globe(on, design));
            for (x, y) in [(19, 10), (18, 12), (18, 13), (17, 15), (21, 8)] {
                on.dot(x + sway, y, b'w');
            }
        }
        Grass => {
            on.fill(20 + sway, 1, b'a', 23, 2);
            on.fill(20 + sway, 3, b'd', 23, 3);
            on.fill(18 + sway, 6, b'i', 27, 1);
            on.blend(17 + sway, 11, 0xaaffffff, 1, 9);
        }
        CherryBlossom => {
            for i in 0..120 {
                let angle = i as f64 * TAU / 120.0;
                on.dot((center_x + sway) as f64 + angle.cos() * 19.4, center_y as f64 + angle.sin() * 19.4, b'B');
            }
            for i in 0..30 {
                on.fill(
                    2 + i,
                    9 - round(i as f64 * 0.22) + round((i as f64 / 4.0).sin()),
                    b'b',
                    1,
                    if i < 14 { 2 } else { 1 },
                );
            }
            for (x, y, radius) in [(5, 8, 3.0), (14, 6, 3.0), (24, 3, 2.6), (30, 3, 1.6)] {
                on.blossom(x, y, radius);
            }
            on.fill(20, 41, b'B', 23, 2);
        }
    }
}

// Habits.

pub const HABIT_DAYS: i32 = 7;

/// The last days of a habit, today on the right. Each day has a plant that is larger the longer the row of days, or
/// nothing for a missed day.
pub fn habit(on: &mut Canvas, look: &Look, streaks: &[i32]) {
    if let Some(design) = &look.own {
        return own::habit(on, design, streaks);
    }
    ground(on, look, 12, 3);
    for (i, streak) in streaks.iter().enumerate() {
        plant(on, look.scene, 5 + i as i32 * 9, 11, (*streak).min(HABIT_DAYS));
    }
}

fn plant(on: &mut Canvas, scene: SceneKind, x: i32, y: i32, size: i32) {
    if size == 0 {
        on.dot(x, y, b'x');
        return;
    }
    match scene {
        Snow => {
            let height = size + 2;
            for j in 0..height {
                let half = round((j * 3) as f64 / height as f64);
                on.fill(x - half, y - height + j, b'e', half * 2 + 1, 1);
                if j % 2 == 0 {
                    on.fill(x - half, y - height + j, b'w', half.max(1), 1);
                }
            }
            on.dot(x, y, b'b');
            if size > 6 {
                // Dressed for the holidays.
                on.dot(x, y - height - 1, b'y');
                on.dot(x - 1, y - 3, b'r');
                on.dot(x + 1, y - 5, b'y');
            }
        }
        Grass => {
            let height = 1 + size;
            on.fill(x, y - height + 1, b'G', 1, height);
            if size > 1 {
                on.dot(x + 1, y - 1, b'g');
            }
            if size > 2 {
                on.dot(x - 1, y - 2, b'g');
            }
            if size > 3 {
                let petal = if size > 5 { b'y' } else { b'r' };
                on.fill(x - 1, y - height, petal, 3, 1);
                on.fill(x, y - height - 1, petal, 1, 3);
                on.dot(x, y - height, if size > 5 { b'd' } else { b'y' });
            }
            if size > 6 {
                on.fill(x - 1, y - height - 1, b'y', 3, 3);
                on.dot(x, y - height, b'd');
            }
        }
        CherryBlossom => {
            let height = 1 + round(size as f64 * 0.6);
            on.fill(x, y - height, b'b', 1, height + 1);
            if size == 1 {
                on.dot(x + 1, y - 1, b'g');
            } else {
                on.blossom(x, y - height - 1, (0.6 + size as f64 * 0.42).min(3.4));
            }
        }
    }
}

// Calendar.

pub const DAY: i32 = 9;

/// Days that are over turn into footprints in the snow, grass or fallen petals. Cells count from the top left one.
pub fn calendar(on: &mut Canvas, look: &Look, over: std::ops::Range<i32>, today: Option<i32>, marked: Option<i32>) {
    if let Some(design) = &look.own {
        return own::calendar(on, design, over, today, marked);
    }
    let corner = |cell: i32| (cell % 7 * DAY, cell / 7 * DAY);
    for cell in over {
        let (x, y) = corner(cell);
        for (i, (dx, dy)) in [(1, 7), (3, 6), (5, 7), (7, 6)].into_iter().enumerate() {
            let odd = i as i32 % 2;
            match look.scene {
                Snow => on.fill(x + dx, y + dy, b'i', 1, 2),
                Grass => on.fill(x + dx, y + dy, if odd == 1 { b'g' } else { b'G' }, 1, 2),
                CherryBlossom => on.fill(x + dx, y + dy, if odd == 1 { b'p' } else { b'q' }, 2 - odd, 1),
            }
        }
    }
    if let Some(cell) = today {
        let (x, y) = corner(cell);
        on.fill(x, y + 8, b'y', DAY, 1);
        on.sprite(SMALL[index(look.scene)], x + look.pick(2, 1, 1), y + 7);
    }
    if let Some(cell) = marked {
        let (x, y) = corner(cell);
        on.fill(x + 3, y + 7, b'r', 3, 2);
    }
}

// Note.

pub const NOTE_ABOVE: i32 = 10;

/// A wooden sign or a hanging plaque to write on, with a board of this height that starts at row NOTE_ABOVE or a bit
/// higher.
pub fn note(on: &mut Canvas, look: &Look) {
    let bottom = on.height;
    if look.scene == CherryBlossom {
        on.fill(30, 0, b'r', 1, 5);
        on.fill(32, 0, b'r', 1, 5);
        on.fill(29, 4, b'r', 5, 2);
        for j in 0..6 {
            on.fill(25 - j * 5, 5 + j, b'a', 13 + j * 10, 1);
        }
        on.blend(1, 10, 0xffd9b48a, 61, bottom - 11);
        on.blend(1, 10, 0xffc29a6e, 61, 1);
        on.blend(1, bottom - 2, 0xffa87d53, 61, 1);
        on.fill(0, 10, b'a', 1, bottom - 11);
        on.fill(62, 10, b'a', 1, bottom - 11);
        for y in (14..bottom - 4).step_by(7) {
            for x in (3..60).step_by(2) {
                if noise(x >> 3, y) % 2 != 0 {
                    on.blend(x, y, 0xffcfa679, 3, 1);
                }
            }
        }
        tree(on, 55, bottom - 3, 3, 3);
        return;
    }
    on.fill(8, 0, b'D', 2, 7);
    on.fill(53, 0, b'D', 2, 7);
    on.blend(1, 6, 0xffc79b6d, 61, bottom - 7);
    for y in (15..bottom - 4).step_by(10) {
        on.blend(1, y, 0xffa87d53, 61, 1);
    }
    on.fill(1, bottom - 2, b'd', 61, 1);
    for i in 0..bottom + 4 {
        on.blend(3 + noise(i, 2) % 54, 8 + noise(i, 3) % (bottom - 11), 0xffbb8e60, 4, 1);
    }
    for (x, y) in [(3, 8), (59, 8), (3, bottom - 4), (59, bottom - 4)] {
        on.dot(x, y, b'T');
    }
    if let Some(design) = &look.own {
        return own::on_note(on, design);
    }
    if look.scene == Snow {
        for x in 0..WIDE {
            let high = 2 + round(1.3 * (x as f64 / 6.0).sin() + 0.7 * (x as f64 / 2.5).sin());
            on.fill(x, 6 - high, b'w', 1, high + 1);
            on.dot(x, 7, b's');
            if x % 9 == 3 {
                on.fill(x, 8, b'i', 1, 2 + x % 3);
            }
        }
        return;
    }
    for x in 0..WIDE {
        let y = 5 + round((x as f64 / 4.0).sin());
        on.dot(x, y, b'G');
        if x % 4 == 0 {
            on.fill(x, y - 1, b'g', 2, 1);
        }
        if x % 15 == 7 {
            on.sprite(&FLOWER[..3], x, y);
        }
    }
    let y = bottom - 5; // A snail.
    on.fill(50, y, b'd', 5, 3);
    on.fill(51, y - 1, b'a', 3, 3);
    on.fill(55, y + 2, b'c', 4, 1);
    on.fill(58, y, b'c', 1, 2);
}

// This PC.

/// How hard the PC works, from 0 to 1, and how far its wheel has turned.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Load {
    pub processor: f64,
    pub memory: f64,
    pub turned: f64,
}

/// Smoke from a cabin, a windmill or a water wheel. More snow, hay or water means more memory in use.
pub fn this_pc(on: &mut Canvas, look: &Look, load: Load) {
    if let Some(design) = &look.own {
        return own::this_pc(on, design, look, load);
    }
    let t = look.t();
    ground(on, look, 29, 5);
    match look.scene {
        Snow => {
            on.fill(34, 9, b'T', 4, 9);
            for i in 0..round(load.processor * 14.0) {
                let up = (t * 0.6 + i as f64 * 3.1) % 22.0;
                let color = if up < 7.0 {
                    0xff9aa3ad
                } else if up < 14.0 {
                    0x999aa3ad
                } else {
                    0x559aa3ad
                };
                on.blend(
                    35.0 + up * 0.7 + (up / 3.0 + i as f64).sin(),
                    8.0 - up * 0.45,
                    color,
                    if up > 7.0 { 3 } else { 2 },
                    2,
                );
            }
            on.fill(15, 18, b'd', 28, 12);
            for y in (20..30).step_by(3) {
                on.fill(15, y, b'D', 28, 1);
            }
            let deep = 1 + round(load.memory * 4.0);
            for j in 0..9 {
                let (x, wide) = (12.0 + j as f64 * 1.6, round(34.0 - j as f64 * 3.2));
                on.fill(x, 19 - j, b'B', wide, 1);
            }
            for j in 0..9 {
                let (x, wide) = (12.0 + j as f64 * 1.6, round(34.0 - j as f64 * 3.2));
                on.fill(x, 19 - j - deep + 1, b'w', wide, deep);
            }
            on.fill(19, 22, b'y', 5, 4);
            on.fill(21, 22, b'D', 1, 4);
            on.fill(33, 21, b'B', 5, 9);
            on.dot(36, 25, b'y');
            on.sprite(PINE, 2, 29);
            on.sprite(PINE, 49, 30);
        }
        Grass => {
            for j in 0..19 {
                let half = 4 + round(j as f64 * 0.22);
                if j % 6 == 5 {
                    on.blend(24 - half, 11 + j, 0xffd9c9ae, half * 2, 1);
                } else {
                    on.fill(24 - half, 11 + j, b'c', half * 2, 1);
                }
            }
            on.fill(20, 8, b'r', 8, 3);
            on.fill(21, 7, b'R', 6, 1);
            on.fill(22, 24, b'D', 4, 6);
            on.fill(22, 17, b'k', 3, 3);
            for sail in 0..4 {
                let (sin, cos) = (load.turned * 2.0 + sail as f64 * PI / 2.0).sin_cos();
                for along in 1..12 {
                    let (x, y) = (24.0 + cos * along as f64, 11.0 + sin * along as f64);
                    on.dot(x, y, b'D');
                    if along > 3 {
                        on.dot(x - sin * 1.4, y + cos * 1.4, b'w');
                        on.dot(x - sin * 2.3, y + cos * 2.3, b's');
                    }
                }
            }
            on.fill(23, 10, b'k', 2, 2);
            for i in 0..round(load.memory * 5.0) {
                let (x, y) = if i > 2 { (42 + i % 3 * 8, 24) } else { (38 + i * 8, 29) };
                on.fill(x, y - 4, b'y', 7, 5);
                on.fill(x + 2, y - 4, b'd', 1, 5);
                on.fill(x + 5, y - 4, b'd', 1, 5);
            }
        }
        CherryBlossom => {
            on.fill(2, 12, b'c', 18, 17);
            on.fill(2, 20, b'b', 18, 1);
            for j in 0..6 {
                on.fill(j, 12 - j, b'T', 23 - j * 2, 1);
            }
            on.fill(6, 22, b'y', 5, 4);
            on.fill(8, 22, b'b', 1, 4);
            let level = round(load.memory * 8.0);
            on.fill(22, 30 - level, b'U', 41, level + 4);
            for x in (22..63).step_by(5) {
                on.fill(x + (look.tick() >> 2) % 5, 30 - level, b'i', 2, 1);
            }
            let (x, y) = (32.0, 17.0);
            for i in 0..70 {
                let (sin, cos) = (i as f64 * 0.09).sin_cos();
                on.dot(x + cos * 10.0, y + sin * 10.0, b'd');
            }
            for paddle in 0..8 {
                let (sin, cos) = (load.turned * 1.4 + paddle as f64 * PI / 4.0).sin_cos();
                for along in 0..11 {
                    on.dot(x + cos * along as f64, y + sin * along as f64, b'b');
                }
                on.fill(x + cos * 11.0 - 1.0, y + sin * 11.0 - 1.0, b'a', 3, 3);
            }
            on.fill(31, 16, b'k', 2, 2);
            for i in 0..round(load.processor * 12.0) {
                on.dot(43 + noise(i, look.tick() >> 1) % 4, 17 + (noise(i, 3) + look.tick() * 2) % 16, b'i');
            }
            tree(on, 54, 30 - level, 7, 5);
        }
    }
}

// Countdown.

/// A sled, a train or a boat on its way, this far from 0 to 1.
pub fn countdown(on: &mut Canvas, look: &Look, way: f64) {
    if let Some(design) = &look.own {
        return own::countdown(on, design, look, way);
    }
    let way = way.clamp(0.0, 1.0);
    match look.scene {
        Snow => {
            for x in 0..WIDE {
                let y = round(9.0 + x as f64 * 0.22 + (x as f64 / 6.0).sin());
                on.fill(x, y, b'w', 1, 2);
                on.fill(x, y + 2, b's', 1, 20);
                if (x as f64) < way * 46.0 + 4.0 && x % 2 != 0 {
                    on.dot(x, y, b'i');
                }
            }
            on.fill(50, 12, b'd', 11, 10);
            for j in 0..5 {
                on.fill(48.0 + j as f64 * 1.4, 12 - j, b'w', round(15.0 - j as f64 * 2.8), 1);
            }
            on.fill(53, 15, b'y', 3, 3);
            let x = round(way * 38.0);
            let y = round(9.0 + (x + 4) as f64 * 0.22);
            on.sprite(SMALL[0], x + 2, y - 2);
            on.fill(x, y - 1, b'r', 9, 1);
            on.dot(x + 8, y - 2, b'r');
        }
        Grass => {
            ground(on, look, 22, 5);
            on.fill(0, 21, b'T', WIDE, 1);
            for x in (0..WIDE).step_by(4) {
                on.fill(x, 22, b'D', 2, 1);
            }
            on.fill(49, 12, b'c', 13, 9);
            on.fill(47, 10, b'r', 16, 2);
            on.fill(49, 8, b'R', 12, 2);
            on.fill(54, 15, b'D', 4, 6);
            on.fill(50, 14, b'i', 3, 3);
            let x = round(way * 26.0);
            for (dx, y, ink, wide, high) in [
                (0, 14, b'u', 9, 6),
                (1, 15, b'i', 3, 2),
                (5, 15, b'i', 3, 2),
                (10, 16, b'r', 9, 4),
                (10, 12, b'r', 4, 5),
                (11, 13, b'i', 2, 2),
                (16, 13, b'k', 2, 3),
                (1, 20, b'k', 2, 2),
                (6, 20, b'k', 2, 2),
                (11, 20, b'k', 2, 2),
                (16, 20, b'k', 2, 2),
            ] {
                on.fill(x + dx, y, ink, wide, high);
            }
            if way < 1.0 {
                for i in 0..4 {
                    let up = (look.t() / 2.0 + i as f64 * 4.0) % 16.0;
                    on.fill((x + 16) as f64 - up * 0.6, 11.0 - up * 0.6, b'w', if up > 6.0 { 3 } else { 2 }, 2);
                }
            }
        }
        CherryBlossom => {
            on.fill(0, 18, b'U', WIDE, 8);
            for i in 0..12 {
                on.fill((noise(i, 2) + (look.tick() >> 2)) % WIDE, 19 + i % 6, b'u', 4, 1);
            }
            on.sprite(BIG_GATE, 46, 20);
            let (x, y) = (round(way * 34.0), (look.tick() % 20 >= 10) as i32);
            on.fill(x, 17 + y, b'd', 15, 2);
            on.fill(x + 1, 19 + y, b'D', 13, 1);
            on.fill(x - 1, 16 + y, b'd', 2, 1);
            on.fill(x + 14, 16 + y, b'd', 2, 1);
            on.fill(x + 11, 8 + y, b'b', 1, 9);
            on.fill(x + 9, 10 + y, b'r', 4, 4);
            on.fill(x + 10, 11 + y, b'y', 2, 2);
            on.sprite(SMALL[2], x + 2, 16 + y);
            for i in 0..5 {
                on.fill(noise(i, 5) % 60, 18 + noise(i, 6) % 6, b'p', 2, 1);
            }
        }
    }
}

// Claude.

/// A campfire, a jar of fireflies or a stone lantern that fades with what is left, from 0 to 1.
pub fn claude(on: &mut Canvas, look: &Look, left: f64) {
    if let Some(design) = &look.own {
        return own::usage(on, design, look, left);
    }
    let t = look.t();
    ground(on, look, 30, 5);
    match look.scene {
        Snow => {
            if left > 0.05 {
                let light = (round((0.14 + 0.03 * (t / 2.0).sin()) * 255.0) as u32) << 24 | 0xe8804a;
                for radius in [20, 15, 10] {
                    halo(on, (31.0, 22), radius, light);
                }
            }
            for (x, y) in [(22, 29), (26, 30), (31, 30), (36, 30), (40, 29)] {
                on.fill(x, y, b'T', 3, 2);
            }
            on.fill(24, 27, b'd', 15, 2);
            on.fill(26, 25, b'D', 11, 2);
            if left > 0.0 {
                flame(on, look, 31.0, 25, left * 21.0, 6.0);
            }
            on.sprite(BUDDIES[0], 4, 30);
            for i in 0..9 {
                on.dot(15 + i, 21 - round(i as f64 * 0.3), b'b');
            }
            on.fill(23, 17, b'w', 3, 3);
            on.sprite(PINE, 51, 30);
        }
        Grass => {
            on.fill(21, 3, b'a', 21, 2);
            on.fill(21, 5, b'd', 21, 2);
            on.blend(18, 7, 0x22d9e8f5, 27, 23);
            on.fill(18, 7, b'i', 1, 23);
            on.fill(44, 7, b'i', 1, 23);
            on.fill(18, 29, b'i', 27, 1);
            on.blend(20, 10, 0x99ffffff, 1, 9);
            on.fill(19, 27, b'G', 25, 2);
            for x in (20..43).step_by(3) {
                on.fill(x, 25, b'g', 1, 2);
            }
            for i in 0..round(left * 22.0) {
                if (look.tick() + i * 5) % 24 <= 3 {
                    continue;
                }
                let x = 21.0 + ((noise(i, 1) % 200) as f64 / 10.0 + (t / 9.0 + i as f64).sin() * 2.0 + 20.0) % 20.0;
                let y = 9.0 + ((noise(i, 2) % 150) as f64 / 10.0 + (t / 11.0 + i as f64).cos() * 2.0 + 15.0) % 15.0;
                on.blend(x - 1.0, y, 0x55f4c542, 3, 1);
                on.blend(x, y - 1.0, 0x55f4c542, 1, 3);
                on.dot(x, y, b'y');
            }
            on.sprite(BUNNY, 50, 30);
            on.sprite(FLOWER, 8, 30);
            on.sprite(MUSHROOM, 2, 31);
        }
        CherryBlossom => {
            let height = round(left * 9.0);
            if height > 0 {
                for radius in [17, 12] {
                    halo(on, (31.0, 14), radius, 0x29f4c542);
                }
            }
            on.fill(30, 1, b't', 3, 2);
            for (x, y, wide) in [(27, 3, 9), (24, 4, 15), (21, 5, 21), (19, 6, 25)] {
                on.fill(x, y, if y == 6 { b'T' } else { b't' }, wide, 1);
            }
            on.fill(24, 7, b'k', 15, 11);
            on.fill(24, 7, b't', 2, 11);
            on.fill(37, 7, b't', 2, 11);
            if height > 0 {
                flame(on, look, 31.0, 17, height as f64, 3.0);
            }
            on.fill(22, 18, b't', 19, 2);
            on.fill(24, 20, b'T', 15, 1);
            on.fill(28, 21, b't', 7, 7);
            on.fill(33, 21, b'T', 2, 7);
            on.fill(24, 28, b't', 15, 3);
            tree(on, 53, 30, 9, 6);
            on.sprite(SMALL[2], 8, 30);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes one sheet with every picture in every scene for a look: cargo test sheet -- --ignored
    #[test]
    fn a_picture_that_asks_for_nothing_stays_as_it_is() {
        let now = Look::new(Snow, 7, 10.0);
        note(&mut Canvas::new(WIDE, 40), &now);
        let still = now.seen();
        weather(&mut Canvas::new(WIDE, WEATHER_HEIGHT), &now, None, 0);
        let moves = now.seen();
        let (later, elsewhere) = (Look::new(Snow, 8, 10.0), Look::new(Grass, 7, 10.0));
        assert!(later.is_like(&still) && !elsewhere.is_like(&still));
        assert!(now.is_like(&moves) && !later.is_like(&moves));
    }

    #[test]
    #[ignore = "writes a picture to look at"]
    fn sheet() {
        let mut all = Canvas::new(3 * 4 * 80, 14 * 50);
        for (column, scene) in [Snow, Grass, CherryBlossom].into_iter().enumerate() {
            for (part, (tick, hour, value)) in
                [(7, 10.0, 0.0), (21, 18.0, 0.35), (47, 23.0, 0.7), (92, 7.0, 1.0)].into_iter().enumerate()
            {
                let look = Look::new(scene, tick, hour);
                let skies = [Sky::Clear, Sky::Cloudy, Sky::Rain, Sky::Storm, Sky::Snow];
                let load = Load { processor: value, memory: value, turned: value };
                let mut row = 0;
                let mut show = |width: i32, height: i32, draw: &dyn Fn(&mut Canvas)| {
                    let mut picture = Canvas::new(width, height);
                    draw(&mut picture);
                    let (left, top) = ((column * 4 + part) as i32 * 80 + 3, row * 50 + 2);
                    all.blend(left - 1, top - 1, 0xff30384f, width + 2, height + 2);
                    for y in 0..height {
                        for x in 0..width {
                            all.blend(left + x, top + y, picture.pixels[(y * width + x) as usize], 1, 1);
                        }
                    }
                    row += 1;
                };
                show(72, EDGE_HEIGHT, &|on| edge(on, &scene.into(), None, part as i32, [0.3, 0.6, 1.0, 1.0][part]));
                show(72, EDGE_HEIGHT, &|on| edge(on, &scene.into(), Some(part * 2), 0, 1.0));
                show(WIDE, 16, &|on| music(on, &look, value, part != 0));
                show(WIDE, 32, &|on| focus(on, &look, value, true));
                show(WIDE, 26, &|on| {
                    buddy(
                        on,
                        &look,
                        Mood { asleep: part == 2, looks: part as i32 - 1, hop: if part == 3 { 12 } else { 0 } },
                    )
                });
                show(WIDE, WEATHER_HEIGHT, &|on| weather(on, &look, Some(skies[part]), 0));
                show(WIDE, WEATHER_HEIGHT, &|on| {
                    weather(on, &look, Some(skies[(part + 4) % 5]), if part == 1 { 9 } else { 0 })
                });
                show(WIDE, 14, &|on| habit(on, &look, &[1, 2, 3, 0, 5, 6, 7]));
                show(WIDE, 45, &|on| calendar(on, &look, 3..16, Some(16), Some(20)));
                show(WIDE, 36, &|on| note(on, &look));
                show(WIDE, 34, &|on| this_pc(on, &look, load));
                show(WIDE, 26, &|on| countdown(on, &look, value));
                show(WIDE, 34, &|on| claude(on, &look, value));
            }
        }
        let bytes: Vec<u8> = all.pixels.iter().flat_map(|pixel| pixel.to_le_bytes()).collect();
        std::fs::write(std::env::temp_dir().join(format!("widget-sheet-{}x{}.bgra", all.width, all.height)), bytes)
            .unwrap();
    }
}
