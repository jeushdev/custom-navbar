//! Draws a scene that somebody made, from its colors, choices and three drawings: the land, what hangs, what moves in the
//! air, the readings of the status bar and what Alt+Tab stands on. `own_widgets.rs` draws its widgets.
use crate::canvas::{noise, round, Canvas};
use crate::design::{shrunk, trimmed, Air, Design, Drawing, Ground, Hanging, LowBattery, Part};
use crate::scene::DockEdge;
use crate::status_art::sky;

/// For what is off, missing or not there yet.
pub const FAINT: u32 = 0x40FF_FFFF;
const SEE_THROUGH: u32 = 0x77FF_FFFF;
/// As high as any drawing.
pub const FULL: i32 = 17;

/// How far something has grown that starts and is done at these points of the whole growth.
pub fn part_of(growth: f64, start: f64, done: f64) -> f64 {
    let part = ((growth - start) / (done - start)).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

fn chance(x: i32, y: i32) -> f64 {
    (noise(x, y) % 100) as f64 / 100.0
}

fn pick<T: Copy>(from: &[T], i: i32) -> T {
    from[i.rem_euclid(from.len() as i32) as usize]
}

/// The highest row of the land at each place.
pub struct Land {
    left: i32,
    tops: Vec<i32>,
    /// What stands on soft land sinks in a little.
    sinks: bool,
}

impl Land {
    /// Never quite at an end, where the land is round.
    pub fn at(&self, x: i32) -> i32 {
        let last = self.tops.len() as i32 - 3;
        self.tops[(x - self.left).min(last).max(2).min(self.tops.len() as i32 - 1) as usize]
    }
}

pub fn width_of(drawing: &Drawing) -> i32 {
    drawing.first().map_or(0, Vec::len) as i32
}

/// A drawing with its lowest row here, or only its upper rows while it comes out of the ground.
pub fn stamp(on: &mut Canvas, design: &Design, drawing: &Drawing, x: i32, bottom: i32, part: f64) {
    let rows = round(drawing.len() as f64 * part).clamp(0, drawing.len() as i32);
    for (row, y) in drawing.iter().zip(bottom - rows + 1..=bottom) {
        for (letter, x) in row.iter().zip(x..).filter(|(letter, _)| **letter != b'.') {
            on.fill_color(x, y, design.color(*letter), 1, 1);
        }
    }
}

/// The same shape in one see-through color.
pub fn stamp_faint(on: &mut Canvas, drawing: &Drawing, x: i32, bottom: i32) {
    for (row, y) in drawing.iter().zip(bottom - drawing.len() as i32 + 1..) {
        for (_, x) in row.iter().zip(x..).filter(|(letter, _)| **letter != b'.') {
            on.fill_color(x, y, FAINT, 1, 1);
        }
    }
}

impl Design {
    pub fn ink(&self, on: &mut Canvas, x: impl Into<f64>, y: impl Into<f64>, letter: u8, columns: i32, rows: i32) {
        on.fill_color(x, y, self.color(letter), columns, rows);
    }

    /// A drawing without empty space around it, at most this wide and high.
    pub fn art(&self, part: Part, widest: i32, highest: i32) -> Drawing {
        shrunk(&trimmed(self.drawing(part)), widest.max(1) as usize, highest.max(1) as usize)
    }

    /// The land from one column up to another, with its lowest row here.
    pub fn land(&self, on: &mut Canvas, across: (i32, i32), bottom: i32, growth: f64) -> Land {
        self.land_of(on, across, bottom, growth, 1.0)
    }

    /// Land that leaves more room for what stands on it, such as only half as high.
    pub fn low_land(&self, on: &mut Canvas, across: (i32, i32), bottom: i32, high: f64) -> Land {
        self.land_of(on, across, bottom, 1.0, high)
    }

    fn land_of(&self, on: &mut Canvas, (left, right): (i32, i32), bottom: i32, growth: f64, high: f64) -> Land {
        let mut tops = vec![];
        for x in left..right.max(left + 1) {
            let (from_end, along, at) = ((x - left).min(right - 1 - x), x - left, x as f64);
            let late = 0.25 * chance(x >> 2, 1);
            let rise = part_of(growth, late, late + 0.5);
            let up = |height: f64| bottom + 1 - round((height * high + 1.0) * rise);
            let top = match self.ground {
                Ground::Mounds => {
                    let rounding = pick(&[3.0, 2.0, 1.0, 0.0], from_end.min(3));
                    up(3.0 + 1.4 * (at / 11.0).sin() + 1.1 * (at / 5.0 + 2.0).sin() - rounding)
                }
                Ground::Steps if from_end < 2 => bottom + 1,
                Ground::Steps => up(pick(&[2.0, 5.0, 5.0, 2.0, 2.0, 5.0, 2.0, 2.0, 7.0, 2.0], along >> 3)),
                Ground::Carpet => up((from_end >> 1).min(round(4.0 * (0.6 + 0.4 * (at / 13.0).sin()))) as f64),
                Ground::Dunes => {
                    let slope = dune(along);
                    up((from_end as f64).min(1.6 + 5.0 * slope * slope))
                }
                Ground::Craters => up(((from_end * 2) as f64).min(match along % 31 {
                    10 | 17 => 3.0,
                    11..=16 => 2.0,
                    9 | 18 => 5.0,
                    _ => 4.0,
                })),
                Ground::Bricks => up(if along % 10 < 6 { 6.0 } else { 4.0 }),
            };
            tops.push(top);
            for y in top..=bottom {
                let letter = match self.ground {
                    Ground::Mounds => b"12"[(y == bottom) as usize],
                    Ground::Steps if y == top => b'1',
                    Ground::Steps => b"32"[(y == top + 1 || (y == top + 2 && x % 3 == 0)) as usize],
                    Ground::Carpet if y > top + 1 => b'3',
                    Ground::Carpet if noise(x, y) % 5 == 0 => b'w',
                    Ground::Carpet => b"21"[(y == top) as usize],
                    Ground::Dunes if y == top => b'1',
                    Ground::Dunes if along % 46 >= 32 => b'3',
                    Ground::Dunes => b"21"[((y * 7 + x + round((at / 4.0).sin() * 1.4)).rem_euclid(6) == 0) as usize],
                    Ground::Craters if y == top => b"13"[(10..=17).contains(&(along % 31)) as usize],
                    Ground::Craters => b"23"[(noise(x >> 1, y) % 11 == 0) as usize],
                    Ground::Bricks if y == top => b'1',
                    Ground::Bricks => {
                        let up = bottom - y;
                        let joint = up % 3 == 2 || (x + up / 3 % 2 * 3).rem_euclid(6) == 0;
                        b"23"[joint as usize]
                    }
                };
                self.ink(on, x, y, letter, 1, 1);
            }
            if self.ground == Ground::Steps && from_end >= 2 && x * 13 % 7 == 0 && rise == 1.0 {
                let blade = x.rem_euclid(2);
                self.ink(on, x, top - 1 - blade, b'1', 1, 1 + blade);
            }
        }
        Land { left, tops, sinks: matches!(self.ground, Ground::Mounds | Ground::Carpet) }
    }

    /// Something that hangs down, all of it still.
    pub fn strand(&self, on: &mut Canvas, x: i32, top: i32, length: i32, kind: Hanging) {
        for i in 0..length {
            let (y, side) = (top + i, if i % 2 == 0 { -1 } else { 1 });
            let sway = |much: f64, every: f64| round(much * (i as f64 / every + x as f64).sin());
            match kind {
                Hanging::Vines => {
                    self.ink(on, x + sway(0.8, 3.0), y, b'5', 1, 1);
                    if i % 3 == 1 {
                        self.ink(on, x + side, y, b'4', 1, 1);
                    }
                }
                Hanging::Kelp => {
                    let x = x + sway(1.1, 2.5);
                    self.ink(on, x, y, if i % 4 < 2 { b'4' } else { b'5' }, 2, 1);
                    if i % 5 == 3 {
                        self.ink(on, x + if side > 0 { 2 } else { -1 }, y, b'4', 1, 1);
                    }
                }
                Hanging::Roots => {
                    self.ink(on, x + sway(0.9, 1.1), y, b'6', 1, 1);
                    if i % 4 == 2 {
                        self.ink(on, x + if noise(x, i) % 2 == 0 { -1 } else { 1 }, y, b'6', 1, 1);
                    }
                }
                Hanging::Strands => {
                    let reach = (i * 3 < length * 2) as i32;
                    for dx in (-reach..=reach).filter(|dx| noise(x + dx, i) % 6 != 0) {
                        self.ink(on, x + dx, y, pick(b"fwFf", noise(x + dx, i + 9)), 1, 1);
                    }
                }
                Hanging::Icicles | Hanging::Lights | Hanging::None => (),
            }
        }
    }

    fn flower(&self, on: &mut Canvas, x: i32, y: i32) {
        self.ink(on, x - 1, y, b'f', 3, 1);
        self.ink(on, x, y - 1, b'f', 1, 3);
        self.ink(on, x, y, b'y', 1, 1);
    }

    /// What hangs from an edge. A size of 1 is for the dock, and less for smaller things.
    pub fn hang(&self, on: &mut Canvas, (left, right): (i32, i32), edge: i32, size: f64, growth: f64) {
        const ICICLES: [i32; 19] = [2, 4, 7, 3, 1, 2, 5, 3, 1, 1, 3, 6, 9, 5, 2, 1, 2, 4, 2];
        const SPAN: i32 = 34; // A string of lights sags between hooks.
        let every = match self.hanging {
            Hanging::None => return,
            Hanging::Vines | Hanging::Roots => 5,
            Hanging::Kelp => 7,
            _ => 4,
        };
        for x in left + 3..right - 3 {
            let (along, late) = (x - left, 0.3 * chance(x, 1));
            let part = part_of(growth, late, late + 0.6);
            match self.hanging {
                Hanging::Icicles => {
                    let length = round(pick(&ICICLES, x) as f64 * size * part);
                    for i in 0..=length {
                        let letter = if i == 0 { b'2' } else { b"31"[(i == length && length > 3) as usize] };
                        self.ink(on, x, edge + i, letter, 1, 1);
                    }
                }
                Hanging::Lights => {
                    if along < 6 || x > right - 6 {
                        continue;
                    }
                    let across = ((along - 6) % SPAN) as f64 / SPAN as f64;
                    let y = edge + 1 + round(26.0 * size * across * (1.0 - across) * part);
                    self.ink(on, x, y, b'6', 1, 1);
                    if along % 7 == 3 && part == 1.0 {
                        self.ink(on, x, y + 1, pick(b"y9f4", along / 7), 2, 2);
                    }
                }
                kind => {
                    let is_wood = matches!(kind, Hanging::Strands | Hanging::Roots);
                    self.ink(on, x, edge, if is_wood { b'6' } else { b'5' }, 1, 1);
                    if along % every != 1 {
                        continue;
                    }
                    let most = if kind == Hanging::Kelp { 13 } else { 11 };
                    let length = round((3 + noise(x, 3) % most) as f64 * size * part);
                    self.strand(on, x, edge + 1, length, kind);
                    if kind == Hanging::Vines && noise(x, 8) % 3 == 0 && length > 3 {
                        self.flower(on, x, edge + length + 1);
                    }
                }
            }
        }
    }

    /// Lets a drawing grow at this place of the land, standing on its own foot.
    pub fn plant(&self, on: &mut Canvas, land: &Land, drawing: &Drawing, x: i32, growth: f64) {
        let feet = drawing.last().into_iter().flatten().zip(x..).filter(|(letter, _)| **letter != b'.');
        let ground = feet.map(|(_, x)| land.at(x)).max().unwrap_or(land.at(x)); // So that no foot hangs in the air.
        stamp(on, self, drawing, x, ground - !land.sinks as i32, growth);
    }

    fn standing(&self, on: &mut Canvas, (left, right): (i32, i32), edge: i32, growth: f64) {
        let land = self.land(on, (left, right), edge, growth);
        let [friend, tall, small] = [Part::Friend, Part::Tall, Part::Small].map(|part| self.art(part, FULL, FULL));
        let (long, tall_wide) = (right - left, width_of(&tall));
        let along = |part: f64| left + round(long as f64 * part);
        for (at, start, aside) in [(0.2, 0.4, tall_wide / 2), (0.45, 0.5, 0), (0.72, 0.55, 0)] {
            let x = along(at) + aside - width_of(&small) / 2;
            self.plant(on, &land, &small, x, part_of(growth, start, start + 0.4));
        }
        self.plant(on, &land, &tall, left + 5, part_of(growth, 0.3, 0.75));
        for (from, at, start) in [(140, 0.58, 0.35), (260, 0.34, 0.4)] {
            if long > from {
                self.plant(on, &land, &tall, along(at) - tall_wide / 2, part_of(growth, start, start + 0.5));
            }
        }
        self.plant(on, &land, &friend, right - width_of(&friend) - 6, part_of(growth, 0.45, 0.95));
    }

    /// On the short top end of an upright dock, and along its right side.
    fn upright(&self, on: &mut Canvas, (left, side): (i32, i32), (top, bottom): (i32, i32), growth: f64) {
        let land = self.land(on, (left, side), top, growth);
        let friend = self.art(Part::Friend, FULL, FULL);
        let x = left + (side - left - width_of(&friend)) / 2;
        self.plant(on, &land, &friend, x, part_of(growth, 0.3, 0.9));
        for y in top + 13..bottom - 6 {
            let down = (y - top) as f64 / (bottom - top) as f64;
            let part = part_of(growth, 0.15 + 0.4 * down, 0.6 + 0.4 * down);
            let (row, turn) = ((y - top) % 19, (y - top) / 19);
            if part == 0.0 {
                continue;
            }
            if matches!(self.hanging, Hanging::Icicles | Hanging::None | Hanging::Lights) {
                if row < 6 {
                    let long = round([2.0, 4.0, 5.0, 3.0, 1.0, 1.0][row as usize] * part);
                    self.ink(on, side, y, b"112333"[row as usize], long, 1);
                }
                if self.hanging == Hanging::Lights && row == 11 {
                    self.ink(on, side, y, pick(b"y9f4", turn), 2, 2);
                }
                continue;
            }
            let x = side + round(1.0 + (y as f64 / 4.0).sin());
            let is_green = matches!(self.hanging, Hanging::Kelp | Hanging::Vines);
            self.ink(on, x, y, if is_green { b'5' } else { b'6' }, 1, 1);
            if y % 4 == 0 {
                self.ink(on, x + 1, y, if self.hanging == Hanging::Roots { b'6' } else { b'4' }, 2, 1);
            }
            if row == 10 && matches!(self.hanging, Hanging::Vines | Hanging::Strands) {
                self.flower(on, x + 1, y - 1);
            }
            if self.hanging == Hanging::Strands && row < 4 {
                for i in 0..4 - (row - 1).abs() {
                    self.ink(on, side + i, y, pick(b"fwF", noise(y, i)), 1, 1);
                }
            }
        }
        if bottom - top > 70 {
            let small = self.art(Part::Small, FULL, FULL);
            let at = bottom - round((bottom - top) as f64 * 0.3) + 3;
            stamp(on, self, &small, side + 1, at, part_of(growth, 0.6, 1.0));
        }
    }

    /// A small picture to know the scene by.
    pub fn postcard(&self, width: i32, height: i32) -> Canvas {
        let mut on = Canvas::new(width, height);
        on.fill_color(0, 0, 0xFF33_3F75, width, height);
        for (x, y, color) in self.air_dots((width, height - 5, height / 2), width / 6, 40) {
            on.fill_color(x, y, color, 1, 1);
        }
        self.hang(&mut on, (0, width), 0, 0.5, 1.0);
        let land = self.land(&mut on, (-6, width + 6), height - 1, 1.0);
        let highest = height - 6;
        let friend = self.art(Part::Friend, width / 3, highest);
        self.plant(&mut on, &land, &self.art(Part::Tall, width / 3, highest), 2, 1.0);
        self.plant(&mut on, &land, &self.art(Part::Small, width / 6, highest), width * 2 / 5, 1.0);
        self.plant(&mut on, &land, &friend, width - width_of(&friend) - 3, 1.0);
        on
    }

    /// All that stands around a dock at this place of the picture: its left, top, right and bottom.
    pub fn around(&self, on: &mut Canvas, edge: DockEdge, dock: (i32, i32, i32, i32), growth: f64) {
        let (left, top, right, bottom) = dock;
        match edge {
            DockEdge::Bottom => self.standing(on, (left, right), top, growth),
            DockEdge::Top => self.hang(on, (left, right), bottom - 1, 1.0, growth),
            DockEdge::Left => self.upright(on, (left, right), (top, bottom), growth),
            DockEdge::Right => {
                let width = on.width;
                self.upright(on, (width - right, width - left), (top, bottom), growth);
                on.pixels.chunks_mut(width as usize).for_each(<[u32]>::reverse);
            }
        }
    }

    /// The spots of what moves in the air, for this many pieces. Some fill all of the picture, and what belongs to the sky
    /// stays in its upper rows. They may lie outside of it.
    pub fn air_dots(&self, (width, height, sky): (i32, i32, i32), count: i32, tick: i32) -> Vec<(i32, i32, u32)> {
        let (mut dots, t) = (vec![], tick as f64);
        let (light, petal, drop) = (self.color(b'w'), self.color(b'f'), self.color(b'3'));
        let mut put = |x: f64, y: f64, color: u32, columns: i32, rows: i32| {
            for dy in 0..rows {
                dots.extend((0..columns).map(|dx| (round(x) + dx, round(y) + dy, color)));
            }
        };
        let (wide, high) = (width as f64, height as f64);
        for i in 0..count {
            let (n, start) = (i as f64, (noise(i, 21) % width.max(1)) as f64);
            let speed = 0.35 + (i % 4) as f64 * 0.15;
            let fall = ((noise(i, 22) % height.max(1)) as f64 + t * speed * 1.5) % high.max(1.0);
            let across = |x: f64| x.rem_euclid(wide.max(1.0));
            match self.air {
                Air::None => (),
                Air::Snow => put(across(start + 2.0 * (t / 14.0 + n).sin()), fall, light, 1, 1),
                Air::Petals => put(across(start - 0.6 * fall + 2.0 * (t / 8.0 + n).sin()), fall, petal, i % 2 + 1, 1),
                Air::Rain => {
                    let y = (noise(i, 22) + tick.wrapping_mul(4)).rem_euclid(height.max(1)) as f64;
                    put(across(start - y * 0.2), y, drop, 1, 3);
                }
                Air::Bubbles => {
                    let (x, y) = (across(start + 2.0 * (t / 9.0 + n).sin()), high - fall);
                    if i % 3 == 0 {
                        put(x + 1.0, y, light, 2, 1);
                        put(x, y + 1.0, light, 1, 2);
                        put(x + 3.0, y + 1.0, SEE_THROUGH, 1, 2);
                        put(x + 1.0, y + 3.0, SEE_THROUGH, 2, 1);
                    } else {
                        put(x, y, 0xB0FF_FFFF, 1, 1);
                    }
                }
                Air::Fireflies => {
                    if (t / 9.0 + n).sin() > -0.1 && i * 5 < count * 3 {
                        let y = (noise(i, 22) % sky.max(1)) as f64 + 3.0 * (t / 20.0 + n).cos();
                        put(start + 4.0 * (t / 25.0 + n).sin(), y, self.color(b'y'), 1, 1);
                    }
                }
                Air::Stars if i == 0 => {
                    let shoots = (tick % 150) as f64; // A shooting star, once in a while.
                    if shoots < 16.0 {
                        for j in 0..6 {
                            let color = if j == 0 { light } else { SEE_THROUGH };
                            let y = sky as f64 * 0.15 + shoots - j as f64 * 0.4;
                            put(wide * 0.2 + shoots * 3.0 - j as f64, y, color, 1, 1);
                        }
                    }
                }
                Air::Stars => {
                    let (y, twinkle) = ((noise(i, 22) % (sky * 4 / 5).max(1)) as f64, (tick + i * 9) % 60);
                    if twinkle > 6 {
                        if i % 5 == 0 && twinkle > 40 {
                            put(start - 1.0, y, SEE_THROUGH, 1, 1);
                            put(start + 1.0, y, SEE_THROUGH, 1, 1);
                            put(start, y - 1.0, SEE_THROUGH, 1, 1);
                            put(start, y + 1.0, SEE_THROUGH, 1, 1);
                        }
                        put(start, y, if i % 3 == 0 { self.color(b'y') } else { light }, 1, 1);
                    }
                }
            }
        }
        dots
    }

    // The status bar and its panel.

    /// The friend, who melts, fades or sinks in as the battery runs low. It is 18 wide.
    pub fn battery(&self, on: &mut Canvas, left: i32, bottom: i32, charge: f64, plugged_in: bool, tick: i32) {
        let mut art = self.art(Part::Friend, 13, 13);
        let (wide, high, empty) = (width_of(&art), art.len() as i32, 1.0 - charge.clamp(0.0, 1.0));
        let x = left + (15 - wide) / 2;
        match self.low_battery {
            LowBattery::Fade => {
                stamp_faint(on, &art, x, bottom);
                let left_over = high - round(empty * high as f64);
                art.drain(..(high - left_over) as usize);
                (0..high).for_each(|y| {
                    if y >= high - left_over {
                        on_row_cleared(on, x, bottom - high + 1 + y, wide);
                    }
                });
                stamp(on, self, &art, x, bottom, 1.0);
            }
            LowBattery::Sink => {
                stamp(on, self, &art, x, bottom, 1.0 - 0.75 * empty);
                if empty > 0.03 {
                    for i in -1..=wide {
                        let heap = (i > 1 && i < wide - 2 && i * 5 % 3 != 0) as i32;
                        self.ink(on, x + i, bottom - heap, b'1', 1, 2);
                    }
                }
            }
            LowBattery::Melt => {
                let gone = round(empty * high as f64 * 0.55);
                let puddle = round(empty * 4.0);
                let head = (high as f64 * 0.42).ceil() as i32;
                art.drain(head.min(high) as usize..(head + gone).min(high) as usize);
                if puddle > 0 {
                    self.ink(on, x - puddle + 1, bottom, b'8', wide + puddle * 2 - 2, 1);
                    if !plugged_in && tick % 8 < 4 {
                        self.ink(on, x, bottom - 3, b'8', 1, 1);
                    }
                }
                stamp(on, self, &art, x, bottom - (puddle > 0) as i32, 1.0);
            }
        }
        if plugged_in {
            for (y, (dx, long)) in [(2, 1), (1, 1), (0, 3), (1, 1), (0, 1)].into_iter().enumerate() {
                self.ink(on, left + 15 + dx, bottom - 8 + y as i32, b'y', long, 1);
            }
        }
    }

    /// The small thing with sparks over it, that goes out from the top. It is 10 wide and 12 high.
    pub fn glow(&self, on: &mut Canvas, x: i32, bottom: i32, left: f64, tick: i32) {
        let art = self.art(Part::Small, 9, 8);
        let (wide, high) = (width_of(&art), art.len() as i32);
        let x = x + (10 - wide) / 2;
        let lit = round(high as f64 * left.clamp(0.0, 1.0));
        stamp_faint(on, &art, x, bottom);
        for y in high - lit..high {
            on_row_cleared(on, x, bottom - high + 1 + y, wide);
        }
        stamp(on, self, &art[(high - lit) as usize..].to_vec(), x, bottom, 1.0);
        for i in 0..round(left * 4.0) {
            let up = (tick / 2 + i * 3) % 6;
            self.ink(on, x + (i * 5 + 1) % wide.max(1), bottom - high - up.min(3), b'y', 1, 1);
        }
    }

    /// Four of the tall thing from low to high, as many of them alive as the signal has bars. It is 15 wide.
    pub fn signal(&self, on: &mut Canvas, bottom: i32, bars: i32) {
        for (i, high) in (0..).zip([4, 6, 8, 11]) {
            let art = self.art(Part::Tall, 3, high);
            // Tall and thin things come out lower than they should, so their foot goes down to the ground.
            let (x, wide) = (i * 4, width_of(&art));
            let missing = high - art.len() as i32;
            let foot = art.last().and_then(|row| row.iter().find(|letter| **letter != b'.')).copied().unwrap_or(b'6');
            let color = if i < bars { self.color(foot) } else { FAINT };
            on.fill_color(x + wide / 2, bottom - missing + 1, color, 1, missing);
            if i < bars {
                stamp(on, self, &art, x, bottom - missing, 1.0);
            } else {
                stamp_faint(on, &art, x, bottom - missing);
            }
        }
    }

    /// The small thing with up to three waves of sound. It is 14 wide.
    pub fn volume(&self, on: &mut Canvas, bottom: i32, percent: i32, tick: i32) {
        let art = self.art(Part::Small, 7, 9);
        let sways = percent > 0 && tick % 12 < 3;
        stamp(on, self, &art, (7 - width_of(&art)) / 2, bottom - sways as i32, 1.0);
        let waves = match percent {
            ..=0 => 0,
            1..34 => 1,
            34..67 => 2,
            _ => 3,
        };
        for i in 0..3 {
            let color = if i < waves { self.color(b'w') } else { FAINT };
            on.fill_color(8 + i * 2, bottom - 3 - i, color, 1, 1 + i * 2);
        }
    }

    /// The battery's picture at the top of the panel, standing in its scene.
    pub fn battery_scene(&self, on: &mut Canvas, charge: f64, plugged_in: bool, hour: f64, tick: i32) {
        const GROUND: i32 = 25;
        sky(on, hour, 7);
        let (width, height) = (on.width, on.height);
        let land = self.land(on, (0, width), GROUND, 1.0);
        self.ink(on, 0, GROUND + 1, b'3', width, height);
        let (tall, small) = (self.art(Part::Tall, 16, 14), self.art(Part::Small, 7, 7));
        self.plant(on, &land, &tall, 4, 1.0);
        self.plant(on, &land, &small, width - 5 - width_of(&small), 1.0);
        self.battery(on, width / 2 - 8, land.at(width / 2), charge, plugged_in, tick);
    }

    /// A switch of 14 by 7 with the small thing as its knob.
    pub fn switch(&self, on: &mut Canvas, is_on: bool, accent: u32) {
        on.fill_color(1, 2, if is_on { 0x9900_0000 | accent & 0xFF_FFFF } else { FAINT }, 12, 3);
        let art = self.art(Part::Small, 6, 7);
        let (wide, high) = (width_of(&art), art.len() as i32);
        stamp(on, self, &art, if is_on { 14 - wide } else { 0 }, (7 + high) / 2 - 1, 1.0);
    }

    /// The volume as a walk of the friend, who leaves a path behind.
    pub fn volume_slider(&self, on: &mut Canvas, end: i32) {
        let width = on.width;
        on.fill_color(0, 9, FAINT, width, 1);
        self.ink(on, 0, 9, b'2', end, 1);
        for x in (0..end).step_by(3) {
            self.ink(on, x, 8, b'1', 2, 1);
        }
        let art = self.art(Part::Friend, 9, 8);
        stamp(on, self, &art, end - width_of(&art) / 2, 8, 1.0);
    }

    /// The top edge of a card is on this row.
    pub fn standing_edge(&self, on: &mut Canvas, edge: i32, with_things: bool) {
        let width = on.width;
        let land = self.land(on, (0, width), edge, 1.0);
        if with_things && width >= 40 {
            let (tall, small) = (self.art(Part::Tall, 14, 11), self.art(Part::Small, 7, 7));
            self.plant(on, &land, &tall, 6, 1.0);
            self.plant(on, &land, &small, width - 9 - width_of(&small), 1.0);
        }
    }
}

/// The part of a dune from 0 at its foot to 1 at its top. The wind side is longer.
fn dune(along: i32) -> f64 {
    let part = (along % 46) as f64 / 46.0;
    if part < 0.68 {
        part / 0.68
    } else {
        (1.0 - part) / 0.32
    }
}

fn on_row_cleared(on: &mut Canvas, x: i32, y: i32, wide: i32) {
    (x..x + wide).for_each(|x| on.erase(x, y));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::{AltTab, Theme};
    use crate::scene::Scene;
    use crate::starters::STARTERS;
    use crate::status_art as art;
    use crate::widget_art::{self, Load, Look, Mood, Sky, DAY, EDGE_HEIGHT, WEATHER_HEIGHT, WIDE};
    use std::sync::Arc;

    const EDGES: [DockEdge; 4] = [DockEdge::Bottom, DockEdge::Top, DockEdge::Left, DockEdge::Right];

    /// Each picture of a scene that somebody made, at one moment, as Windows shows it around the dock or in a widget.
    fn all_pictures(design: &Design, value: f64, tick: i32, show: &mut dyn FnMut(Canvas)) {
        let theme = Theme::Own(Arc::new(design.clone()));
        for edge in EDGES {
            let (width, height) = if edge == DockEdge::Bottom || edge == DockEdge::Top { (150, 18) } else { (18, 90) };
            let mut scene = Scene::new(theme.clone(), edge, width, height);
            (0..tick).for_each(|_| {
                scene.particles(false, true);
            });
            let (width, height) = (scene.width(), scene.height());
            let mut on = Canvas::new(width, height);
            on.pixels = scene.draw(value, true, true).to_vec();
            show(on);
        }
        let look = Look::new(theme.clone(), tick, value * 23.0);
        let draw = |show: &mut dyn FnMut(Canvas), width, height, draw: &dyn Fn(&mut Canvas)| {
            let mut on = Canvas::new(width, height);
            draw(&mut on);
            show(on);
        };
        let plugged_in = value == 0.6;
        let mood = Mood { asleep: value < 0.2, looks: 1, hop: if value > 0.9 { 12 } else { 0 } };
        let load = Load { processor: value, memory: value, turned: value };
        let sky = [Some(Sky::Clear), Some(Sky::Rain), Some(Sky::Snow)][tick as usize % 3];
        let variant = tick % 5;
        draw(show, 18, 14, &|on| art::battery(on, &theme, 0, 13, value, plugged_in, tick));
        draw(show, 10, 14, &|on| art::glow(on, &theme, 0, 12, value, tick));
        draw(show, 15, 14, &|on| art::signal(on, &theme, 12, round(value * 4.0)));
        draw(show, 14, 14, &|on| art::volume(on, &theme, 11, round(value * 100.0), tick));
        draw(show, 14, 7, &|on| art::switch(on, &theme, value > 0.5, 0xFF6CC24A));
        draw(show, 63, 28, &|on| art::battery_scene(on, &theme, value, plugged_in, value * 23.0, tick));
        draw(show, 63, 10, &|on| art::volume_slider(on, &theme, value));
        draw(show, 80, 20, &|on| art::standing_edge(on, &theme, true));
        draw(show, 80, 13, &|on| art::hanging_edge(on, &theme));
        draw(show, 72, EDGE_HEIGHT, &|on| widget_art::edge(on, &theme, None, variant, value.max(0.4)));
        draw(show, 72, EDGE_HEIGHT, &|on| widget_art::edge(on, &theme, Some(4), 0, 1.0));
        draw(show, WIDE, 16, &|on| widget_art::music(on, &look, value, true));
        draw(show, WIDE, 32, &|on| widget_art::focus(on, &look, value, true));
        draw(show, WIDE, 26, &|on| widget_art::buddy(on, &look, mood));
        draw(show, WIDE, WEATHER_HEIGHT, &|on| widget_art::weather(on, &look, sky, 0));
        draw(show, WIDE, 14, &|on| widget_art::habit(on, &look, &[1, 2, 3, 0, 5, 6, 7]));
        draw(show, WIDE, DAY * 5, &|on| widget_art::calendar(on, &look, 3..16, Some(16), Some(20)));
        draw(show, WIDE, 36, &|on| widget_art::note(on, &look));
        draw(show, WIDE, 34, &|on| widget_art::this_pc(on, &look, load));
        draw(show, WIDE, 26, &|on| widget_art::countdown(on, &look, value));
        draw(show, WIDE, 34, &|on| widget_art::claude(on, &look, value));
    }

    #[test]
    fn draws_any_scene_everywhere() {
        let mut designs: Vec<Design> = STARTERS.iter().map(Design::from).collect();
        for (i, letter) in (*b".k7").into_iter().enumerate() {
            // Nothing drawn at all, and drawings without a gap, with each choice.
            for choice in 0..7 {
                let mut design = designs[i].clone();
                design.ground = pick(Ground::ALL, choice);
                design.hanging = pick(Hanging::ALL, choice);
                design.air = pick(Air::ALL, choice);
                design.low_battery = pick(LowBattery::ALL, choice);
                design.alt_tab = pick(AltTab::ALL, choice);
                Part::ALL.iter().for_each(|part| design.set_drawing(*part, vec![vec![letter; 16]; 17]));
                designs.push(design);
            }
        }
        for design in &designs {
            for (value, tick) in [(0.0, 0), (0.1, 7), (0.6, 41), (1.0, 163)] {
                let mut count = 0;
                all_pictures(design, value, tick, &mut |_| count += 1);
                assert_eq!(count, 25);
            }
            for (long, thick) in [(1, 1), (9, 3), (700, 24)] {
                for edge in EDGES {
                    let (width, height) =
                        if matches!(edge, DockEdge::Bottom | DockEdge::Top) { (long, thick) } else { (thick, long) };
                    let mut scene = Scene::new(Theme::Own(Arc::new(design.clone())), edge, width, height);
                    [0.0, 0.5, 1.0].into_iter().for_each(|growth| {
                        scene.draw(growth, true, true);
                    });
                }
            }
        }
    }

    /// Something stands on each kind of land, and nothing hangs in the air.
    #[test]
    fn what_stands_there_reaches_the_ground() {
        for ground in Ground::ALL {
            let mut design = Design::from(&STARTERS[3]);
            design.ground = *ground;
            let mut on = Canvas::new(120, 40);
            let land = design.land(&mut on, (0, 120), 36, 1.0);
            let post: Drawing = vec![vec![b'k']; 5];
            for x in 4..115 {
                let mut on = on.clone();
                design.plant(&mut on, &land, &post, x, 1.0);
                let column: Vec<u32> = (0..36).map(|y| on.pixels[(y * 120 + x) as usize]).collect();
                let top = column.iter().position(|pixel| *pixel != 0).unwrap();
                let gaps = column[top..].iter().filter(|pixel| **pixel == 0).count();
                assert!(gaps <= 1, "{ground:?} at {x}: {gaps}");
            }
        }
    }

    #[test]
    #[ignore = "writes a picture to look at"]
    fn own_sheet() {
        const WIDTH: i32 = 960;
        let mut all = Canvas::new(WIDTH, 2600);
        all.fill_color(0, 0, 0xFF26_2F4C, WIDTH, all.height);
        let (mut left, mut top, mut lowest) = (4, 4, 0);
        for (i, start) in STARTERS.iter().enumerate() {
            let value: f64 = [0.6, 0.35, 1.0, 0.8, 0.15, 0.5][i];
            all_pictures(&Design::from(start), value.max(0.3), [40, 27, 5, 33, 58, 91][i], &mut |on| {
                if left + on.width > WIDTH - 4 {
                    (left, top, lowest) = (4, lowest + 5, 0);
                }
                for y in 0..on.height {
                    for x in 0..on.width {
                        all.blend(left + x, top + y, on.pixels[(y * on.width + x) as usize], 1, 1);
                    }
                }
                (left, lowest) = (left + on.width + 5, lowest.max(top + on.height));
            });
            (left, top, lowest) = (4, lowest + 14, 0);
        }
        let bytes: Vec<u8> = all.pixels.iter().flat_map(|pixel| pixel.to_le_bytes()).collect();
        let name = format!("own-sheet-{}x{}.bgra", all.width, all.height);
        std::fs::write(std::env::temp_dir().join(name), bytes).unwrap();
    }
}
