//! The snow scene of the C# dock (Scene.cs), standing on the bottom dock.

pub const ROOM: i32 = 30;
pub const ROOM_ABOVE: i32 = 54;
const PARTICLES: usize = 30;

const SNOWMAN: &[&str] = &[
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
const PINE: &[&str] = &[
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

fn color(c: u8) -> u32 {
    match c {
        b'w' => 0xfff6f8fc,
        b's' => 0xffc3d0e2,
        b'i' => 0xffa9cdec,
        b'k' => 0xff2b2f38,
        b'o' => 0xffe8804a,
        b'r' => 0xffd9573f,
        b'e' => 0xff2f6b4a,
        _ => 0xff6e4536,
    }
}

pub struct Scene {
    pub width: i32,
    pub height: i32,
    dock_right: i32,
    dock_bottom: i32,
    still: Vec<u32>,
    pub frame: Vec<u32>,
    fall: [f64; PARTICLES],
    growth: f64,
    tick: i32,
}

impl Scene {
    pub fn new(dock_width: i32, dock_height: i32) -> Self {
        let (width, height) = (dock_width + 2 * ROOM, ROOM_ABOVE + 23);
        let size = (width * height) as usize;
        Scene {
            width,
            height,
            dock_right: ROOM + dock_width,
            dock_bottom: ROOM_ABOVE + dock_height,
            still: vec![0; size],
            frame: vec![0; size],
            fall: std::array::from_fn(|i| (i as i32 * 53 % height) as f64),
            growth: -1.0,
            tick: 0,
        }
    }

    pub fn draw(&mut self, growth: f64, with_particles: bool, move_particles: bool) {
        if growth != self.growth {
            self.growth = growth;
            self.still.fill(0);
            self.draw_snow(ROOM, self.dock_right);
        }
        if move_particles {
            self.tick += 1;
        }
        self.frame.copy_from_slice(&self.still);
        if with_particles {
            (0..PARTICLES).for_each(|i| self.particle(i, move_particles));
        }
    }

    fn grown(&self, start: f64, done: f64) -> f64 {
        let part = ((self.growth - start) / (done - start)).clamp(0.0, 1.0);
        part * part * (3.0 - 2.0 * part)
    }

    fn particle(&mut self, i: usize, moves: bool) {
        let (width, height) = (self.width as f64, self.height as f64);
        if moves {
            self.fall[i] += 0.35 + (i % 4) as f64 * 0.15;
        }
        if self.fall[i] > height {
            self.fall[i] = 0.0;
        }
        let x = (i * 37 % 100) as f64 / 100.0 * width + 2.0 * (self.tick as f64 / 14.0 + i as f64).sin();
        let (x, y) = (((x % width + width) % width) as i32, self.fall[i] as i32);
        let behind_dock = x >= ROOM && x < self.dock_right && y >= ROOM_ABOVE && y < self.dock_bottom;
        if !behind_dock {
            dot(&mut self.frame, self.width, self.height, x, y, b'w');
        }
    }

    fn draw_snow(&mut self, left: i32, right: i32) {
        const ICICLES: [i32; 13] = [0, 0, 1, 2, 1, 0, 0, 0, 1, 0, 0, 0, 0];
        let edge = ROOM_ABOVE;
        let mut surface = Vec::with_capacity((right - left) as usize);
        for x in left..right {
            let from_end = (x - left).min(right - 1 - x);
            let mound = (5.0 * (1.0 - (right - 13 - x).abs() as f64 / 20.0)).max(0.0);
            let rounding = match from_end {
                0 => 4,
                1 => 2,
                2 => 1,
                _ => 0,
            };
            let wave = 1.4 * (x as f64 / 11.0).sin() + 1.1 * (x as f64 / 5.0 + 2.0).sin();
            let full = round(edge as f64 - 3.0 - wave - mound) + rounding;
            let late = 0.2 * chance(x / 4, 1);
            let top = edge + 1 - round((edge + 1 - full) as f64 * self.grown(0.1 + late, 0.65 + late));
            surface.push(top);
            let hangs = if from_end < 3 { 0 } else { round(ICICLES[(x % 13) as usize] as f64 * self.grown(0.6, 1.0)) };
            for y in top..=edge + hangs {
                self.dot(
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
        let ground = |x: i32| surface[(x - left) as usize];
        let built = SNOWMAN.len() - part_of(SNOWMAN, self.grown(0.4, 0.95));
        self.sprite(&SNOWMAN[built..], right - 18, ground(right - 13));
        self.sprite(&PINE[..part_of(PINE, self.grown(0.3, 0.75))], left + 9, ground(left + 13) + 1);
        self.sprite(&PINE[..part_of(PINE, self.grown(0.4, 0.85))], left + 20, ground(left + 24) + 1);
        for i in 0..60 {
            let x = left + noise(i, 11) % (right - left);
            let part = (self.growth - 0.6 * chance(i, 12)) / 0.3;
            if part > 0.0 && part < 1.0 {
                self.dot(x, (part * ground(x) as f64) as i32, b'w');
            }
        }
    }

    fn sprite(&mut self, rows: &[&str], x: i32, bottom: i32) {
        for (j, row) in rows.iter().enumerate() {
            for (i, c) in row.bytes().enumerate().filter(|(_, c)| *c != b'.') {
                self.dot(x + i as i32, bottom - rows.len() as i32 + 1 + j as i32, c);
            }
        }
    }

    fn dot(&mut self, x: i32, y: i32, c: u8) {
        dot(&mut self.still, self.width, self.height, x, y, c);
    }
}

fn dot(pixels: &mut [u32], width: i32, height: i32, x: i32, y: i32, c: u8) {
    if x >= 0 && x < width && y >= 0 && y < height {
        pixels[(y * width + x) as usize] = color(c);
    }
}

fn part_of(rows: &[&str], part: f64) -> usize {
    round(rows.len() as f64 * part) as usize
}

fn chance(x: i32, y: i32) -> f64 {
    (noise(x, y) % 100) as f64 / 100.0
}

fn noise(x: i32, y: i32) -> i32 {
    let n = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263)) as u32;
    let n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) & 0xFFFF) as i32
}

fn round(value: f64) -> i32 {
    (value + 0.5).floor() as i32
}
