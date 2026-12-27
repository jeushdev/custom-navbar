//! Draws the pixel art around the dock or the Start panel. All positions are in art pixels. At the bottom, things stand
//! on its top edge. At the top there is no room for that, so they hang from its bottom edge. On an upright dock they
//! stand on its short top end and grow along the side facing the screen. Everything can be drawn partly grown: snow
//! piles up, plants grow, and things that are built go up from the ground.

use crate::canvas::Canvas;
use crate::design::{Design, Theme};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SceneKind {
    Snow,
    Grass,
    CherryBlossom,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockEdge {
    Bottom,
    Top,
    Left,
    Right,
}

const ROOM: i32 = 30;
const ROOM_ABOVE: i32 = 54;
const ROOM_BELOW: i32 = 44;
const GAP: i32 = 2;
const PARTICLES: usize = 30;

type Sprite = &'static [&'static str];
const SNOWMAN: Sprite = &[
    "...kkkk...",
    "...kkkk...",
    "..kkkkkk..",
    "...wwww...",
    "..wkwwkw..",
    "..wwoooo..",
    "..wwwwws..",
    "..rrrrrr..",
    ".wwwwrrws.",
    "bwwkwrrwwb",
    "wwwwwwwwws",
    "wwwkwwwwss",
    ".wwwwwwss.",
];
const PINE: Sprite = &[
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
    "....b....",
];
const BUNNY: Sprite = &[".c.c....", ".c.c....", ".cccc...", "ckccc...", ".cccccc.", ".ccccccw", ".cc..cc."];
const FLOWER: Sprite = &[".r.", "ryr", ".r.", ".G.", "GG."];
const MUSHROOM: Sprite = &[".rrr.", "rwrrr", "rrrwr", "..c..", "..c.."];
const LANTERN: Sprite =
    &["...T...", "..TTT..", ".TTTTT.", "..tyt..", "..tyt..", ".TTTTT.", "...t...", "...t...", "..ttt.."];
const GATE: Sprite = &[
    "r................r",
    "rrrrrrrrrrrrrrrrrr",
    ".RRRRRRRRRRRRRRRR.",
    "...rR...rR...rR...",
    "...rR...rR...rR...",
    "..rrrrrrrrrrrrrr..",
    "...rR........rR...",
    "...rR........rR...",
    "...rR........rR...",
    "...rR........rR...",
    "...rR........rR...",
    "...rR........rR...",
    "...rR........rR...",
    "...kk........kk...",
];

fn color(c: u8) -> u32 {
    match c {
        b'w' => 0xfff6f8fc,
        b's' => 0xffc3d0e2,
        b'i' => 0xffa9cdec,
        b'k' => 0xff2b2f38,
        b'o' => 0xffe8804a,
        b'r' => 0xffd9573f,
        b'g' => 0xff6cc24a,
        b'G' => 0xff3f8f35,
        b'd' => 0xff8a5a3a,
        b'D' => 0xff6b432a,
        b'y' => 0xfff4c542,
        b'p' => 0xfff7b6cc,
        b'q' => 0xffe58bae,
        b'l' => 0xffffe3ec,
        b'b' => 0xff6e4536,
        b'B' => 0xff523126,
        b't' => 0xff9aa3ad,
        b'T' => 0xff6f7882,
        b'e' => 0xff2f6b4a,
        b'c' => 0xffefe2cc,
        b'a' => 0xff93654a,
        b'Q' => 0xffc4648f,
        b'R' => 0xffa83a2c,
        _ => unreachable!("no color {}", c as char),
    }
}

/// The icon of the program: the snowman on a piece of the dock. Returns how many pixels it has on each side, and the pixels.
pub fn emblem() -> (i32, Vec<u32>) {
    const SIDE: i32 = 16;
    let mut pixels = vec![0; (SIDE * SIDE) as usize];
    let mut dot = |x: i32, y: i32, argb: u32| pixels[(y * SIDE + x) as usize] = argb;
    for y in 0..SIDE {
        for x in 0..SIDE {
            let is_corner = (x == 0 || x == SIDE - 1) && (y == 0 || y == SIDE - 1);
            if !is_corner {
                let ground = 13 - (4..12).contains(&x) as i32;
                dot(x, y, if y > ground { color(b'w') } else { 0xFF2A4A7F });
            }
        }
    }
    [(2, 3), (13, 2), (1, 8), (14, 9), (12, 6)].into_iter().for_each(|(x, y)| dot(x, y, color(b'w')));
    for (y, row) in SNOWMAN.iter().enumerate() {
        for (x, letter) in row.bytes().enumerate().filter(|(_, letter)| *letter != b'.') {
            dot(x as i32 + 3, y as i32 + 1, color(letter));
        }
    }
    (SIDE, pixels)
}

/// Pixels as 0xAARRGGBB, either fully opaque or empty.
struct Picture {
    width: i32,
    height: i32,
    pixels: Vec<u32>,
}

impl Picture {
    fn new(width: i32, height: i32) -> Self {
        Picture { width, height, pixels: vec![0; (width * height) as usize] }
    }

    fn dot(&mut self, x: i32, y: i32, c: u8) {
        if x >= 0 && x < self.width && y >= 0 && y < self.height {
            self.pixels[(y * self.width + x) as usize] = color(c);
        }
    }

    fn sprite(&mut self, rows: &[&str], x: i32, bottom: i32) {
        for (row, y) in rows.iter().zip(bottom - rows.len() as i32 + 1..) {
            for (c, x) in row.bytes().zip(x..) {
                if c != b'.' {
                    self.dot(x, y, c);
                }
            }
        }
    }

    /// Comes up out of the ground.
    fn rise(&mut self, rows: Sprite, x: i32, ground: i32, part: f64) {
        self.sprite(&rows[..round(rows.len() as f64 * part) as usize], x, ground);
    }

    /// Goes up from its lowest row.
    fn build(&mut self, rows: Sprite, x: i32, ground: i32, part: f64) {
        self.sprite(&rows[rows.len() - round(rows.len() as f64 * part) as usize..], x, ground);
    }

    /// A bud that opens into a flower.
    fn bloom(&mut self, x: i32, bottom: i32, part: f64) {
        if part >= 1.0 {
            self.sprite(&FLOWER[..3], x, bottom);
        } else if part > 0.0 {
            self.dot(x + 1, bottom - 1, if part < 0.6 { b'g' } else { b'r' });
        }
    }

    fn vine(&mut self, x: i32, top: i32, full_length: i32, with_flower: bool, part: f64) {
        let sway = |i: i32| round(0.8 * (i as f64 / 3.0 + x as f64).sin());
        let length = round(full_length as f64 * part);
        for i in 0..length {
            self.dot(x + sway(i), top + i, b'G');
            if i % 3 == 1 {
                self.dot(x + sway(i) + if i % 2 == 0 { 1 } else { -1 }, top + i, b'g');
            }
        }
        if with_flower {
            self.bloom(x - 1 + sway(length), top + length + 2, part);
        }
    }

    /// Blossoms hanging in a row, wide at the top and thin at the end.
    fn strand(&mut self, x: i32, top: i32, length: i32, part: f64) {
        for i in 0..round(length as f64 * part) {
            let reach = if i < length * 2 / 3 { 1 } else { 0 };
            for dx in -reach..=reach {
                if noise(x + dx, i) % 6 != 0 {
                    self.dot(x + dx, top + i, b"plqp"[(noise(x + dx, i + 9) % 4) as usize]);
                }
            }
        }
    }

    /// A round cluster lit from the top left, with a ragged edge.
    fn blossom(&mut self, center_x: i32, center_y: i32, radius: f64) {
        if radius < 0.5 {
            return;
        }
        let reach = radius.ceil() as i32;
        for y in -reach..=reach {
            for x in -reach..=reach {
                let distance = (x * x + y * y) as f64;
                let noise = noise(center_x + x, center_y + y);
                if distance > radius * radius + 1.0 || (distance > (radius - 1.0) * (radius - 1.0) && noise % 3 == 0) {
                    continue;
                }
                let shade = (x as f64 * 0.5 + y as f64) / radius + (noise % 5) as f64 * 0.12 - 0.24;
                let c = if shade < -0.6 {
                    b'l'
                } else if shade < 0.1 {
                    b'p'
                } else if shade < 0.65 {
                    b'q'
                } else {
                    b'Q'
                };
                self.dot(center_x + x, center_y + y, c);
            }
        }
    }
}

/// How far everything has grown, from 0 for nothing to 1 for all of it.
#[derive(Clone, Copy, PartialEq)]
struct Growth(f64);

impl Growth {
    /// How far something has grown that starts and is done at these points of the whole growth.
    fn of(self, start: f64, done: f64) -> f64 {
        let part = ((self.0 - start) / (done - start)).clamp(0.0, 1.0);
        part * part * (3.0 - 2.0 * part)
    }
}

/// The height of the ground at each place along the dock.
struct Ground {
    left: i32,
    tops: Vec<i32>,
}

impl Ground {
    fn at(&self, x: i32) -> i32 {
        self.tops[(x - self.left) as usize]
    }
}

pub struct Scene {
    kind: SceneKind,
    /// Drawn in place of the kind.
    own: Option<Arc<Design>>,
    edge: DockEdge,
    /// Where the dock's top left corner is in the picture.
    pub dock_x: i32,
    pub dock_y: i32,
    dock_right: i32,
    dock_bottom: i32,
    still: Picture,
    frame: Picture,
    grown: Option<Growth>, // What `still` shows.
    fall: [f64; PARTICLES],
    tick: i32,
}

impl Scene {
    pub fn new(theme: impl Into<Theme>, edge: DockEdge, dock_width: i32, dock_height: i32) -> Self {
        let (kind, own) = match theme.into() {
            Theme::Ready(kind) => (kind, None),
            Theme::Own(design) => (SceneKind::Snow, Some(design)),
        };
        let (dock_x, dock_y, width, height) = match edge {
            DockEdge::Top => (ROOM, GAP, dock_width + 2 * ROOM, GAP + dock_height + ROOM_BELOW),
            DockEdge::Left => (GAP, ROOM, GAP + dock_width + ROOM, ROOM + dock_height + GAP),
            DockEdge::Right => (ROOM, ROOM, ROOM + dock_width + GAP, ROOM + dock_height + GAP),
            DockEdge::Bottom => (ROOM, ROOM_ABOVE, dock_width + 2 * ROOM, ROOM_ABOVE + 23),
        };
        Scene {
            kind,
            own,
            edge,
            dock_x,
            dock_y,
            dock_right: dock_x + dock_width,
            dock_bottom: dock_y + dock_height,
            still: Picture::new(width, height),
            frame: Picture::new(width, height),
            grown: None,
            fall: std::array::from_fn(|i| (i as i32 * 53 % height) as f64),
            tick: 0,
        }
    }

    pub fn width(&self) -> i32 {
        self.frame.width
    }

    pub fn height(&self) -> i32 {
        self.frame.height
    }

    /// Draws a frame: the scenery as far as it has grown, and maybe the particles, a step further if they move.
    pub fn draw(&mut self, growth: f64, with_particles: bool, move_particles: bool) -> &[u32] {
        self.still(growth);
        self.frame.pixels.copy_from_slice(&self.still.pixels);
        for (x, y, argb) in self.particles(with_particles, move_particles) {
            self.frame.pixels[(y * self.still.width + x) as usize] = argb;
        }
        &self.frame.pixels
    }

    /// The scenery without particles, as far as it has grown.
    pub fn still(&mut self, growth: f64) -> &[u32] {
        let growth = Growth(growth);
        if self.grown != Some(growth) {
            self.grown = Some(growth);
            self.still.pixels.fill(0);
            if let Some(design) = self.own.clone() {
                let mut canvas = Canvas::new(self.width(), self.height());
                let dock = (self.dock_x, self.dock_y, self.dock_right, self.dock_bottom);
                design.around(&mut canvas, self.edge, dock, growth.0);
                self.still.pixels = canvas.pixels;
                return &self.still.pixels;
            }
            match self.edge {
                DockEdge::Bottom => self.draw_standing(growth),
                DockEdge::Top => self.draw_hanging(growth),
                DockEdge::Left => self.draw_upright(growth, 1),
                DockEdge::Right => self.draw_upright(growth, -1),
            }
        }
        &self.still.pixels
    }

    /// Where the pixels of the snow, fireflies or petals are, and their color. Nothing if they are not shown.
    pub fn particles(&mut self, shown: bool, move_them: bool) -> Vec<(i32, i32, u32)> {
        self.tick += move_them as i32;
        let mut dots = vec![];
        if let Some(design) = self.own.as_ref().filter(|_| shown) {
            let sky = if self.edge == DockEdge::Bottom { ROOM_ABOVE - 12 } else { self.height() };
            dots = design.air_dots((self.width(), self.height(), sky), PARTICLES as i32, self.tick);
            dots.retain(|(x, y, _)| !self.is_dock(*x, *y));
        } else if shown {
            (0..PARTICLES).for_each(|i| self.add_particle(i, move_them, &mut dots));
        }
        dots.retain(|(x, y, _)| (0..self.width()).contains(x) && (0..self.height()).contains(y));
        dots
    }

    fn add_particle(&mut self, i: usize, moves: bool, dots: &mut Vec<(i32, i32, u32)>) {
        let (width, height, n, tick) = (self.width(), self.height(), i as i32, self.tick as f64);
        let wave = |speed: f64| tick / speed + i as f64;
        let x = (n * 37 % 100) as f64 / 100.0 * width as f64;
        if self.kind == SceneKind::Grass {
            if i > 13 || wave(9.0).sin() < -0.1 {
                return;
            }
            let home = if self.dock_y == ROOM_ABOVE { 20 + n * 11 % 34 } else { 6 + n * 53 % (height - 12) };
            let (x, y) = ((x + 4.0 * wave(25.0).sin()) as i32, (home as f64 + 3.0 * wave(20.0).cos()) as i32);
            if !self.is_dock(x, y) {
                dots.push((x, y, color(b'y')));
            }
            return;
        }
        let blossom = self.kind == SceneKind::CherryBlossom;
        if moves {
            self.fall[i] += (0.35 + (i % 4) as f64 * 0.15) * if blossom { 0.7 } else { 1.0 };
        }
        if self.fall[i] > height as f64 {
            self.fall[i] = 0.0;
        }
        let fall = self.fall[i];
        let x = x + if blossom { -0.6 * fall + 2.0 * wave(8.0).sin() } else { 2.0 * wave(14.0).sin() };
        let (x, y) = (((x % width as f64 + width as f64) % width as f64) as i32, fall as i32);
        if self.is_dock(x, y) {
            return; // Behind it.
        }
        dots.push((x, y, color(if blossom { b'p' } else { b'w' })));
        if blossom && i % 2 == 1 {
            dots.push((x + 1, y, color(b'p')));
        }
    }

    fn is_dock(&self, x: i32, y: i32) -> bool {
        x >= self.dock_x && x < self.dock_right && y >= self.dock_y && y < self.dock_bottom
    }

    fn draw_standing(&mut self, growth: Growth) {
        match self.kind {
            SceneKind::Snow => self.draw_snow(growth),
            SceneKind::Grass => self.draw_grass(growth),
            SceneKind::CherryBlossom => self.draw_cherry_garden(growth),
        }
    }

    fn draw_hanging(&mut self, growth: Growth) {
        let (left, right, edge) = (self.dock_x, self.dock_right, self.dock_bottom - 1);
        let picture = &mut self.still;
        match self.kind {
            SceneKind::Snow => {
                const ICICLES: [i32; 19] = [2, 4, 7, 3, 1, 2, 5, 3, 1, 1, 3, 6, 9, 5, 2, 1, 2, 4, 2];
                for x in left + 3..right - 3 {
                    let late = 0.25 * chance(x, 1);
                    let part = growth.of(late, late + 0.5);
                    if part == 0.0 {
                        continue;
                    }
                    let length = round(ICICLES[x as usize % ICICLES.len()] as f64 * part);
                    for y in 0..=length {
                        picture.dot(
                            x,
                            edge + y,
                            if y == 0 {
                                b's'
                            } else if y == length && length > 3 {
                                b'w'
                            } else {
                                b'i'
                            },
                        );
                    }
                }
                const SPAN: i32 = 34; // A string of lights sags between hooks.
                for x in left + 6..right - 6 {
                    let along = ((x - left - 6) % SPAN) as f64 / SPAN as f64;
                    let y = edge + 3 + round(32.0 * along * (1.0 - along));
                    let across = (x - left) as f64 / (right - left) as f64;
                    if across < growth.of(0.3, 0.75) {
                        picture.dot(x, y, b'k');
                    }
                    if (x - left) % 7 != 3 || across >= growth.of(0.45, 1.0) {
                        continue; // The lights go on one by one.
                    }
                    let c = b"rygi"[((x - left) / 7 % 4) as usize];
                    for (dx, dy) in [(0, 1), (0, 2), (1, 1), (1, 2)] {
                        picture.dot(x + dx, y + dy, c);
                    }
                }
            }
            SceneKind::Grass => {
                for x in left + 3..right - 3 {
                    if chance(x, 8) >= growth.of(0.0, 0.35) {
                        continue;
                    }
                    picture.dot(x, edge, b'G');
                    picture.dot(x, edge + 1, if x % 3 == 0 { b'g' } else { b'G' });
                    let late = 0.3 * chance(x, 9);
                    if noise(x, 1) % 4 == 0 {
                        picture.vine(x, edge + 1, 3 + noise(x, 2) % 5, false, growth.of(0.2 + late, 0.6 + late));
                    }
                }
                for x in (left + 9..right - 6).step_by(13) {
                    let late = 0.25 * chance(x, 9);
                    picture.vine(x, edge + 1, 9 + noise(x, 3) % 10, true, growth.of(0.15 + late, 0.75 + late));
                }
            }
            SceneKind::CherryBlossom => {
                let (middle, reach) = ((left + right) / 2, ((right - left) / 2) as f64 * growth.of(0.0, 0.4));
                for x in left + 3..right - 3 {
                    if ((x - middle).abs() as f64) < reach {
                        picture.dot(x, edge, if x % 9 < 7 { b'b' } else { b'B' });
                    }
                }
                let lanterns = [22, 50, 79].map(|part| left + (right - left) * part / 100);
                for x in (left + 6..right - 6).step_by(4) {
                    let late = 0.35 * chance(x, 9);
                    if !lanterns.iter().any(|lantern| (lantern - 2..=lantern + 8).contains(&x)) {
                        picture.strand(x, edge + 1, 4 + noise(x, 4) % 14, growth.of(0.2 + late, 0.65 + late));
                    }
                }
                for x in lanterns {
                    let lowered = round(11.0 * growth.of(0.45, 0.9)); // Lets the lantern down from behind the dock.
                    for y in 1..lowered - 5 {
                        picture.dot(x + 3, edge + y, b'k');
                    }
                    picture.sprite(&LANTERN[(6 - lowered).max(0) as usize..6], x, edge + lowered);
                }
            }
        }
    }

    /// Inward is 1 if the screen is to the right of the dock, or -1 if it is to the left.
    fn draw_upright(&mut self, growth: Growth, inward: i32) {
        let (kind, left, right, bottom, edge) =
            (self.kind, self.dock_x, self.dock_right, self.dock_bottom, self.dock_y);
        let picture = &mut self.still;
        let (middle, side) = ((left + right) / 2, if inward > 0 { right } else { left - 1 });
        let top_at = |x: i32| {
            let from_end = (x - left).min(right - 1 - x);
            edge + 1 - round(((from_end + 1).min(4) + 1) as f64 * growth.of(0.0, 0.35))
        };
        for x in left..right {
            let top = top_at(x);
            for y in top..=edge {
                let c = match kind {
                    SceneKind::Snow => {
                        if y == edge {
                            b's'
                        } else {
                            b'w'
                        }
                    }
                    SceneKind::Grass => {
                        if y == top {
                            b'g'
                        } else if y == top + 1 {
                            b'G'
                        } else {
                            b'd'
                        }
                    }
                    SceneKind::CherryBlossom => {
                        if y > top + 1 {
                            b'G'
                        } else if y == top {
                            b'p'
                        } else {
                            b'q'
                        }
                    }
                };
                picture.dot(x, y, c);
            }
        }
        match kind {
            SceneKind::Snow => picture.build(SNOWMAN, middle - 5, top_at(middle), growth.of(0.3, 0.8)),
            SceneKind::Grass => picture.rise(BUNNY, middle - 4, top_at(middle) - 1, growth.of(0.45, 0.75)),
            SceneKind::CherryBlossom => small_tree(picture, growth, middle - 1 + inward, top_at(middle), 9, 5, 0.2),
        }

        for y in edge + 12..bottom - 8 {
            let down = (y - edge) as f64 / (bottom - edge) as f64;
            let up = 1.0 - down;
            match kind {
                SceneKind::Snow => {
                    if (y - edge - 12) % 19 != 0 {
                        continue;
                    }
                    const LEDGE: [i32; 6] = [2, 4, 5, 3, 1, 1]; // Snow caught on the side, with an icicle under it.
                    let part = growth.of(0.15 + 0.4 * down, 0.5 + 0.5 * down);
                    for (length, row) in LEDGE.into_iter().zip(0..) {
                        for i in 0..round(length as f64 * part) {
                            picture.dot(
                                side + inward * i,
                                y + row,
                                if row < 2 {
                                    b'w'
                                } else if row == 2 {
                                    b's'
                                } else {
                                    b'i'
                                },
                            );
                        }
                    }
                }
                SceneKind::Grass => {
                    if up >= growth.of(0.0, 0.85) {
                        continue; // Climbs from the bottom.
                    }
                    let x = side + inward * round(1.0 + (y as f64 / 4.0).sin());
                    picture.dot(x, y, b'G');
                    if y % 4 == 0 {
                        for i in [1, 2] {
                            picture.dot(x + inward * i, y - i + 1, b'g');
                        }
                    }
                    if y % 23 == 7 {
                        picture.bloom(
                            x + if inward > 0 { 1 } else { -3 },
                            y + 1,
                            growth.of(0.25 + 0.5 * up, 0.5 + 0.5 * up),
                        );
                    }
                }
                SceneKind::CherryBlossom => {
                    if up >= growth.of(0.0, 0.75) {
                        continue;
                    }
                    let x = side + inward * round(0.6 + 0.8 * (y as f64 / 6.0).sin());
                    let part = growth.of(0.2 + 0.45 * up, 0.55 + 0.45 * up);
                    picture.dot(x, y, b'b');
                    picture.dot(x - inward, y, b'B');
                    match (y - edge) % 17 {
                        0 => picture.blossom(x + inward * 2, y, (2 + noise(y, 7) % 2) as f64 * part),
                        8 => picture.blossom(x + inward, y, part),
                        _ => (),
                    }
                }
            }
        }
    }

    fn draw_snow(&mut self, growth: Growth) {
        const ICICLES: [i32; 13] = [0, 0, 1, 2, 1, 0, 0, 0, 1, 0, 0, 0, 0];
        let (left, right, edge) = (self.dock_x, self.dock_right, self.dock_y);
        let picture = &mut self.still;
        let mut ground = Ground { left, tops: vec![] };
        for x in left..right {
            let from_end = (x - left).min(right - 1 - x);
            let mound = (5.0 * (1.0 - (right - 13 - x).abs() as f64 / 20.0)).max(0.0);
            let rounding = match from_end {
                0 => 4,
                1 => 2,
                2 => 1,
                _ => 0,
            };
            let full =
                round(edge as f64 - 3.0 - 1.4 * (x as f64 / 11.0).sin() - 1.1 * (x as f64 / 5.0 + 2.0).sin() - mound)
                    + rounding;
            let late = 0.2 * chance(x / 4, 1);
            let top = edge + 1 - round((edge + 1 - full) as f64 * growth.of(0.1 + late, 0.65 + late));
            ground.tops.push(top);
            let hangs = if from_end < 3 { 0 } else { round(ICICLES[(x % 13) as usize] as f64 * growth.of(0.6, 1.0)) };
            for y in top..=edge + hangs {
                picture.dot(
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
        picture.build(SNOWMAN, right - 18, ground.at(right - 13), growth.of(0.4, 0.95));
        picture.rise(PINE, left + 9, ground.at(left + 13) + 1, growth.of(0.3, 0.75));
        picture.rise(PINE, left + 20, ground.at(left + 24) + 1, growth.of(0.4, 0.85));
        for i in 0..60 {
            // The snow that piles up.
            let x = left + noise(i, 11) % (right - left);
            let part = (growth.0 - 0.6 * chance(i, 12)) / 0.3;
            if part > 0.0 && part < 1.0 {
                picture.dot(x, (part * ground.at(x) as f64) as i32, b'w');
            }
        }
    }

    fn draw_grass(&mut self, growth: Growth) {
        const STEPS: [i32; 10] = [3, 6, 6, 3, 3, 6, 3, 3, 9, 3];
        let (left, right, edge) = (self.dock_x, self.dock_right, self.dock_y);
        let picture = &mut self.still;
        let mut ground = Ground { left: left + 2, tops: vec![] };
        for x in left + 2..right - 2 {
            let step = (x - left - 2) >> 3;
            let height = if right - x < 20 { 6 } else { STEPS[step as usize % STEPS.len()] };
            let late = 0.25 * chance(step, 1);
            let top = edge + 2 - round((height + 1) as f64 * growth.of(late, late + 0.4));
            ground.tops.push(top);
            for y in top..=edge + 1 {
                let depth = y - top;
                let c = if depth == 0 {
                    b'g'
                } else if depth == 1 || (depth == 2 && x % 3 == 0) {
                    b'G'
                } else if (x * 5 + y * 3) % 7 == 0 {
                    b'D'
                } else {
                    b'd'
                };
                picture.dot(x, y, c);
            }
            if x * 13 % 7 != 0 {
                continue;
            }
            let blade = round(if x % 2 == 1 { 2.0 } else { 1.0 } * growth.of(0.35 + late, 0.6 + late));
            for i in 1..=blade {
                picture.dot(x, top - i, b'g');
            }
        }
        picture.rise(BUNNY, right - 16, ground.at(right - 12) - 1, growth.of(0.7, 0.95));
        picture.rise(MUSHROOM, left + 13, ground.at(left + 15) - 1, growth.of(0.5, 0.8));
        for offset in [30, 58, 84, 120, 150, 184] {
            let late = 0.25 * chance(offset, 1);
            if left + offset < right - 24 {
                picture.rise(
                    FLOWER,
                    left + offset - 1,
                    ground.at(left + offset) - 1,
                    growth.of(0.4 + late, 0.75 + late),
                );
            }
        }
    }

    /// Several small trees, a red gate and a lantern on ground covered in petals.
    fn draw_cherry_garden(&mut self, growth: Growth) {
        let (left, right, edge) = (self.dock_x, self.dock_right, self.dock_y);
        let picture = &mut self.still;
        let ground = petal_ground(picture, growth, left, right, edge);
        let along = |part: i32| left + (right - left) * part / 100;
        for (x, height, radius, start) in
            [(left + 17, 11, 7, 0.15), (along(40), 8, 5, 0.3), (along(72), 9, 6, 0.2), (right - 15, 12, 7, 0.35)]
        {
            small_tree(picture, growth, x, ground.at(x), height, radius, start);
        }
        picture.build(GATE, along(55) - 9, ground.at(along(55)) + 1, growth.of(0.3, 0.75));
        picture.build(LANTERN, along(25), ground.at(along(25)) + 1, growth.of(0.45, 0.8));
    }
}

fn petal_ground(picture: &mut Picture, growth: Growth, left: i32, right: i32, edge: i32) -> Ground {
    let mut ground = Ground { left, tops: vec![] };
    for x in left..right {
        let from_end = (x - left).min(right - 1 - x);
        let full = edge - (from_end / 2).min(round(4.0 * (0.6 + 0.4 * (x as f64 / 13.0).sin())));
        let late = 0.15 * chance(x / 4, 1);
        let top = edge + 1 - round((edge + 1 - full) as f64 * growth.of(late, late + 0.35));
        ground.tops.push(top);
        for y in top..=edge {
            picture.dot(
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
        if noise(x, 5) % 9 == 0 && chance(x, 7) < growth.of(0.5, 1.0) {
            picture.dot(x, edge + 1 + noise(x, 6) % 2, b'p'); // A few petals spill over the edge.
        }
    }
    ground
}

/// The trunk goes up first, carrying the blossoms that then open.
fn small_tree(picture: &mut Picture, growth: Growth, x: i32, ground: i32, full_height: i32, radius: i32, start: f64) {
    let up = growth.of(start, start + 0.35);
    if up == 0.0 {
        return;
    }
    let trunk_height = round(full_height as f64 * up);
    for j in -1..trunk_height {
        for (c, dx) in [(b'a', 0), (b'b', 1), (b'B', 2)] {
            picture.dot(x + dx + j / 5, ground - j, c);
        }
    }
    let (top, wide) = (ground - trunk_height, radius as f64);
    let [first, second, last] =
        [(0.15, 0.55), (0.2, 0.6), (0.1, 0.65)].map(|(from, to)| growth.of(start + from, start + to));
    picture.blossom(x + 2 - round((wide + 1.0) * first), top, (wide - 2.0) * first);
    picture.blossom(x + 2 + round(wide * second), top + 1, (wide - 2.0) * second);
    picture.blossom(x + 2, top - round(3.0 * last), wide * last);
}

/// From 0 up to 1, different for each place, so that not everything grows at once.
fn chance(x: i32, y: i32) -> f64 {
    (noise(x, y) % 100) as f64 / 100.0
}

/// The same two numbers always give the same result, so a scene looks the same each time it is drawn.
fn noise(x: i32, y: i32) -> i32 {
    let n = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263)) as u32;
    let n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) & 0xFFFF) as i32
}

fn round(value: f64) -> i32 {
    (value + 0.5).floor() as i32
}
