//! What the window switcher shows. Each scenery of the dock has its own: in the snow every window is a wooden sign and a
//! snowman hops to the chosen one, under cherry blossom they hang from a branch, and on grass they are the cars of a train.
//! The screen is always 960 units wide here.
use crate::canvas::Canvas;
use crate::design::{AltTab, Design, Hanging, Part, Theme};
use crate::graphics::{Font, Graphics, Pen, Place, Text};
use crate::icon::Icon;
use crate::scene::SceneKind;
use crate::windows_list::Window;
use std::cell::Cell;
use std::sync::Arc;
use windows::core::Result;

pub const SCREEN_WIDTH: f32 = 960.0;
const CELL: f32 = 4.0;
const GAP: f32 = 9.0;
const BIG_SIGN: f32 = 250.0;
const SMALL_SIGN: f32 = 122.0;
const SIDE_MARGIN: f32 = 20.0;
const PICTURE_RATIO: f32 = 0.625;

const BOARD: u32 = 0xed262624;
const WHITE: u32 = 0xffffffff;
const EDGE: u32 = 0x80ffffff;
const NO_PICTURE: u32 = 0xff1b1b1a;
const SNOW: u32 = 0xfff6f8fc;
const POST: u32 = 0xff523126;
const POST_LIGHT: u32 = 0xff93654a;
const ROPE: u32 = 0xffd9573f;
const PETAL: u32 = 0xfff7b6cc;
const DARK_PETAL: u32 = 0xffe58bae;
const IRON: u32 = 0xff2b2f38;
const STEEL: u32 = 0xff9aa3ad;
const ROOF: u32 = 0xffefe2cc;
const SHINE: u32 = 0x40ffffff;
const DIM: u32 = 0x610c101c;
const MARKED: u32 = 0x33ffffff;
const CAR_COLORS: [u32; 6] = [0xffd9573f, 0xff3f8f35, 0xff3f6fb5, 0xffc4648f, 0xffb8791f, 0xff2f6b4a];

const ROPE_LENGTHS: [f32; 6] = [60.0, 96.0, 72.0, 104.0, 64.0, 88.0];
const CAR_WIDTH: f32 = 292.0;
const CAR_STEP: f32 = CAR_WIDTH + 18.0;
const ENGINE_CELL: f32 = 7.0;
const WHEEL: f32 = 17.0;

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
const FLOWER: Sprite = &[".r.", "ryr", ".r.", ".G.", "GG."];
const ENGINE: Sprite = &[
    "....kkkk............",
    "....kkkk....yy......",
    ".....kk.....yy..rrrrrrr",
    ".....kk....kkkk.riiiiir",
    ".....kk....kkkk.riiiiir",
    "..rrrrrrrrrrrrrrriiiiir",
    ".rrrrrrrrrrrrrrrrrrrrrr",
    "yrrrrrrrrrrrrrrrrrrrrrr",
    "yrrroooooooooooooooooor",
    ".rrroooooooooooooooooor",
    "kkkkkkkkkkkkkkkkkkkkkkk",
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
        b'b' => 0xff6e4536,
        b'B' => 0xff523126,
        b'a' => 0xff93654a,
        b'p' => 0xfff7b6cc,
        b'q' => 0xffe58bae,
        b'l' => 0xffffe3ec,
        b'Q' => 0xffc4648f,
        b'g' => 0xff6cc24a,
        b'G' => 0xff3f8f35,
        b'd' => 0xff8a5a3a,
        b'D' => 0xff6b432a,
        b'y' => 0xfff4c542,
        b't' => 0xff9aa3ad,
        b'T' => 0xff6f7882,
        _ => unreachable!("no color {}", c as char),
    }
}

/// One open window in the switcher.
#[derive(Clone)]
pub struct Sign {
    pub window: Window,
    pub title: String,
    pub icon: Option<Arc<Icon>>,
    /// Without a live picture, the app's icon shows instead.
    pub has_picture: bool,
    /// From 0, a small sign, to 1, the chosen one at full size.
    growth: f32,
    /// Where the sign and the window's picture on it are, and how bright the picture is, from 0 to 1.
    pub place: Place,
    pub picture: Place,
    pub light: f32,
}

impl Sign {
    pub fn new(window: Window, title: String, icon: Option<Arc<Icon>>) -> Self {
        Sign {
            window,
            title,
            icon,
            has_picture: false,
            growth: 0.0,
            place: Place::default(),
            picture: Place::default(),
            light: 1.0,
        }
    }
}

/// The colors of what is not drawn from pixels.
struct Paint {
    post: u32,
    post_light: u32,
    /// Lies on the signs, and flies off when the friend hops.
    cap: u32,
    rope: u32,
    petals: [u32; 2],
    cars: [u32; 6],
    roof: u32,
}

const PAINT: Paint = Paint {
    post: POST,
    post_light: POST_LIGHT,
    cap: SNOW,
    rope: ROPE,
    petals: [PETAL, DARK_PETAL],
    cars: CAR_COLORS,
    roof: ROOF,
};

impl Paint {
    fn of(design: &Design) -> Self {
        let wood = design.color(b'6');
        let lighter = u32::from_be_bytes(wood.to_be_bytes().map(|part| part.saturating_add(0x2C)));
        Paint {
            post: wood,
            post_light: lighter,
            cap: design.color(b'1'),
            rope: design.color(b'9'),
            petals: [design.color(b'f'), design.color(b'F')],
            cars: [b'9', b'5', b'7', b'F', b'4', b'3'].map(|letter| design.color(letter)),
            roof: design.color(b'w'),
        }
    }
}

/// Square pixels, each a few units wide.
struct Pixels {
    width: i32,
    height: i32,
    colors: Vec<u32>,
}

impl Pixels {
    fn new(width: i32, height: i32) -> Self {
        Pixels { width, height, colors: vec![0; (width * height) as usize] }
    }

    fn dot(&mut self, x: i32, y: i32, c: u8) {
        if (0..self.width).contains(&x) && (0..self.height).contains(&y) {
            self.colors[(y * self.width + x) as usize] = color(c);
        }
    }

    fn sprite(&mut self, rows: Sprite, x: i32, bottom: i32) {
        for (j, row) in rows.iter().enumerate() {
            for (i, c) in row.bytes().enumerate().filter(|(_, c)| *c != b'.') {
                self.dot(x + i as i32, bottom - rows.len() as i32 + 1 + j as i32, c);
            }
        }
    }

    fn of(rows: Sprite, width: i32) -> Self {
        let mut pixels = Pixels::new(width, rows.len() as i32);
        pixels.sprite(rows, 0, rows.len() as i32 - 1);
        pixels
    }

    fn from(canvas: Canvas) -> Self {
        Pixels { width: canvas.width, height: canvas.height, colors: canvas.premultiplied() }
    }

    fn draw(&self, pen: &Pen, x: f32, y: f32, cell: f32) -> Result<()> {
        pen.picture(
            &self.colors,
            self.width,
            self.height,
            place(x, y, self.width as f32 * cell, self.height as f32 * cell),
            true,
        )
    }
}

/// A bit of snow or a petal that flies off.
struct Bit {
    x: f32,
    y: f32,
    speed_x: f32,
    speed_y: f32,
    life: f32,
    color: u32,
    size: f32,
}

/// Something that is pulled towards its goal, a little past it and back.
#[derive(Clone, Copy, Default)]
struct Spring {
    value: f32,
    speed: f32,
}

impl Spring {
    fn at(value: f32) -> Self {
        Spring { value, speed: 0.0 }
    }

    /// Returns whether it still moves.
    fn step(&mut self, goal: f32, stiffness: f32, damping: f32, seconds: f32) -> bool {
        self.speed += ((goal - self.value) * stiffness - self.speed * damping) * seconds;
        self.value += self.speed * seconds;
        if (goal - self.value).abs() >= 0.002 || self.speed.abs() >= 0.02 {
            return true;
        }
        *self = Spring::at(goal);
        false
    }
}

enum Scenery {
    Trail { ground: Pixels, snowman: Pixels, at: Spring },
    Branch { blossoms: Pixels, angles: Vec<Spring> },
    Train { rails: Pixels, engine: Pixels, middle: Spring },
}

pub struct SwitchScene {
    pub signs: Vec<Sign>,
    pub chosen: usize,
    /// How far the scene has faded in, from 0 to 1.
    pub presence: f32,
    height: f32,
    scenery: Scenery,
    paint: Paint,
    bits: Vec<Bit>,
    random: Cell<u32>,
}

impl SwitchScene {
    /// Starts with this sign already chosen, before anything shows. The height is in units.
    pub fn new(theme: &Theme, signs: Vec<Sign>, chosen: usize, height: f32) -> Self {
        let scenery = match theme {
            Theme::Own(design) => own_scenery(design),
            Theme::Ready(SceneKind::Snow) => {
                Scenery::Trail { ground: snowy_ground(), snowman: Pixels::of(SNOWMAN, 10), at: Spring::default() }
            }
            Theme::Ready(SceneKind::CherryBlossom) => Scenery::Branch { blossoms: blossoming_branch(), angles: vec![] },
            Theme::Ready(SceneKind::Grass) => {
                Scenery::Train { rails: rails(), engine: Pixels::of(ENGINE, 23), middle: Spring::default() }
            }
        };
        let mut scene = SwitchScene {
            signs,
            chosen,
            presence: 0.0,
            height,
            scenery,
            paint: theme.own().map_or(PAINT, |design| Paint::of(design)),
            bits: vec![],
            random: Cell::new(0x9E37_79B9),
        };
        scene.settle();
        scene.place_signs();
        scene
    }

    /// Whether pointing at a sign chooses it. Otherwise it takes a click: the train would roll away under the mouse.
    pub fn pointing_chooses(&self) -> bool {
        !matches!(self.scenery, Scenery::Train { .. })
    }

    pub fn choose(&mut self, index: usize) {
        if index == self.chosen {
            return;
        }
        let direction = if index > self.chosen { 1.0 } else { -1.0 };
        self.chosen = index;
        if self.presence == 0.0 {
            return;
        }
        let x = middle(self.signs[index].place);
        let ground = self.ground();
        let (cap, petals) = (self.paint.cap, self.paint.petals);
        match &mut self.scenery {
            Scenery::Trail { .. } => self.scatter(x, ground - 4.0, -direction * 40.0, -60.0, CELL, &[cap]),
            Scenery::Branch { angles, .. } => {
                for (i, angle) in angles.iter_mut().enumerate() {
                    angle.speed -= direction
                        * match i.abs_diff(index) {
                            0 => 0.9,
                            1 => 0.6,
                            _ => 0.25,
                        };
                }
                self.scatter(x, 80.0, -direction * 30.0, 110.0, 8.0, &petals);
            }
            Scenery::Train { .. } => (),
        }
    }

    /// Puts everything where it belongs at once.
    fn settle(&mut self) {
        for i in 0..self.signs.len() {
            self.signs[i].growth = self.goal(i);
        }
        self.bits.clear();
        let chosen = self.chosen as f32;
        match &mut self.scenery {
            Scenery::Trail { at, .. } => *at = Spring::at(chosen),
            Scenery::Branch { angles, .. } => *angles = vec![Spring::default(); self.signs.len()],
            Scenery::Train { middle, .. } => *middle = Spring::at(chosen),
        }
    }

    fn goal(&self, index: usize) -> f32 {
        if index == self.chosen {
            1.0
        } else {
            0.0
        }
    }

    /// Moves everything on by this many seconds. Returns whether anything still moves.
    pub fn advance(&mut self, seconds: f32, animated: bool) -> bool {
        if !animated {
            self.presence = 1.0;
            self.settle();
            self.place_signs();
            return false;
        }
        const STEP: f32 = 0.004;
        let mut moves = false;
        for _ in 0..(seconds.min(0.05) / STEP).ceil() as i32 {
            self.presence = approach(self.presence, 1.0, 16.0 * STEP);
            for i in 0..self.signs.len() {
                self.signs[i].growth = approach(self.signs[i].growth, self.goal(i), 20.0 * STEP);
            }
            let chosen = self.chosen as f32;
            moves = match &mut self.scenery {
                Scenery::Trail { at, .. } => at.step(chosen, 240.0, 25.0, STEP),
                Scenery::Branch { angles, .. } => {
                    angles.iter_mut().filter_map(|angle| angle.step(0.0, 70.0, 3.6, STEP).then_some(())).count() > 0
                }
                Scenery::Train { middle, .. } => middle.step(chosen, 170.0, 21.0, STEP),
            };
        }
        for bit in &mut self.bits {
            (bit.x, bit.y, bit.life) =
                (bit.x + bit.speed_x * seconds, bit.y + bit.speed_y * seconds, bit.life - seconds);
        }
        self.bits.retain(|bit| bit.life > 0.0);
        self.place_signs();
        moves
            || !self.bits.is_empty()
            || self.presence != 1.0
            || (0..self.signs.len()).any(|i| self.signs[i].growth != self.goal(i))
    }

    pub fn sign_at(&self, x: f32, y: f32) -> Option<usize> {
        if let Scenery::Train { .. } = self.scenery {
            if let Some(i) = (0..self.signs.len()).find(|i| self.icon_place(*i).contains(x, y)) {
                return Some(i);
            }
            if self.overview().contains(x, y) {
                return Some(self.chosen);
            }
        }
        self.signs.iter().position(|sign| sign.place.contains(x, y))
    }

    // Where things are.

    fn ground(&self) -> f32 {
        (self.height * 0.72 / CELL).round() * CELL
    }

    fn place_signs(&mut self) {
        let ground = self.ground();
        if let Scenery::Train { .. } = self.scenery {
            let top = self.car_top();
            for i in 0..self.signs.len() {
                let x = self.car_x(i);
                let sign = &mut self.signs[i];
                sign.place = place(x, top, CAR_WIDTH, 210.0);
                sign.picture = place(x + CAR_WIDTH / 2.0 - 132.0, top + 10.0, 264.0, 165.0);
                sign.light = 0.62 + 0.38 * sign.growth;
            }
            return;
        }
        // In a row: the chosen one is big, the others share what is left of the width.
        let others = self.signs.len() as f32 - 1.0;
        let small = if others == 0.0 {
            SMALL_SIGN
        } else {
            SMALL_SIGN.min((SCREEN_WIDTH - 2.0 * SIDE_MARGIN - BIG_SIGN) / others - GAP)
        };
        let grown: f32 = self.signs.iter().map(|sign| sign.growth).sum();
        let mut x = (SCREEN_WIDTH - self.signs.len() as f32 * small - grown * (BIG_SIGN - small) - others * GAP) / 2.0;
        for i in 0..self.signs.len() {
            let growth = self.signs[i].growth;
            let width = small + (BIG_SIGN - small) * growth;
            let header = 21.0 + 4.0 * growth;
            let picture = (width - 12.0) * PICTURE_RATIO;
            let height = header + picture + 6.0;
            let at = x + width / 2.0;
            let (at, top) = match &self.scenery {
                // They swing but stay upright, because Windows can't tilt their live pictures.
                Scenery::Branch { angles, .. } => {
                    let length = rope_length(i, growth);
                    (at - angles[i].value.sin() * length, knot_height(at) + angles[i].value.cos() * length)
                }
                _ => (at, ground - 56.0 - height - 14.0 * growth),
            };
            let sign = &mut self.signs[i];
            sign.place = place(at - width / 2.0, top, width, height);
            sign.picture = place(sign.place.x + 6.0, top + header, width - 12.0, picture);
            x += width + GAP;
        }
    }

    fn car_top(&self) -> f32 {
        (self.height * 0.417).round()
    }

    /// It rolls in from the left.
    fn car_x(&self, index: usize) -> f32 {
        let Scenery::Train { middle, .. } = &self.scenery else { return 0.0 };
        (SCREEN_WIDTH - CAR_WIDTH) / 2.0 + (index as f32 - middle.value) * CAR_STEP - (1.0 - self.presence) * 240.0
    }

    fn icon_step(&self) -> f32 {
        ((SCREEN_WIDTH - 80.0) / self.signs.len() as f32).min(44.0)
    }

    /// The icons above the train, which show all of it.
    fn overview(&self) -> Place {
        let width = (self.signs.len() as f32 * self.icon_step() + 20.0).max(240.0);
        place((SCREEN_WIDTH - width) / 2.0, self.car_top() - 112.0, width, 70.0)
    }

    fn icon_place(&self, index: usize) -> Place {
        let (overview, step) = (self.overview(), self.icon_step());
        place(middle(overview) + (index as f32 - self.signs.len() as f32 / 2.0) * step, overview.y + 5.0, step, 40.0)
    }

    // Drawing.

    pub fn draw(&self, pen: &Pen, graphics: &Graphics) -> Result<()> {
        match &self.scenery {
            Scenery::Trail { ground, snowman, at } => self.draw_trail(pen, graphics, ground, snowman, at.value)?,
            Scenery::Branch { blossoms, angles } => {
                for (i, sign) in self.signs.iter().enumerate() {
                    let knot = middle(sign.place) + angles[i].value.sin() * rope_length(i, sign.growth);
                    for side in [-1.0, 1.0] {
                        pen.line(
                            (knot, knot_height(knot)),
                            (middle(sign.place) + side * sign.place.width * 0.32, sign.place.y),
                            2.5,
                            self.paint.rope,
                        )?;
                    }
                    self.draw_sign(pen, graphics, i)?;
                }
                blossoms.draw(pen, 0.0, 0.0, CELL)?;
            }
            Scenery::Train { rails, engine, middle } => self.draw_train(pen, graphics, rails, engine, middle.value)?,
        }
        for bit in &self.bits {
            let snap = |v: f32| (v / CELL).round() * CELL;
            pen.fill(place(snap(bit.x), snap(bit.y), bit.size, bit.size), 0.0, bit.color)?;
        }
        Ok(())
    }

    fn draw_trail(&self, pen: &Pen, graphics: &Graphics, art: &Pixels, snowman: &Pixels, at: f32) -> Result<()> {
        let ground = self.ground();
        art.draw(pen, (SCREEN_WIDTH - 232.0 * CELL) / 2.0, ground - 20.0 * CELL, CELL)?;
        for sign in &self.signs {
            let (middle, top, foot) = (middle(sign.place), sign.place.y + sign.place.height - 4.0, ground + 6.0);
            pen.fill(place(middle - 5.0, top, 10.0, foot - top), 0.0, self.paint.post)?;
            pen.fill(place(middle - 5.0, top, 4.0, foot - top), 0.0, self.paint.post_light)?;
            pen.fill(place(middle - 14.0, foot - 5.0, 28.0, 9.0), 0.0, self.paint.cap)?;
        }
        // The snowman hops behind the signs.
        let last = self.signs.len() - 1;
        let from = (at.floor().max(0.0) as usize).min(last);
        let part = at - from as f32;
        let x = middle(self.signs[from].place) * (1.0 - part)
            + middle(self.signs[(from + 1).min(last)].place) * part
            + 12.0;
        snowman.draw(pen, x, ground + 8.0 - snowman.height as f32 * CELL - (at - at.round()).abs() * 70.0, CELL)?;
        for (i, sign) in self.signs.iter().enumerate() {
            self.draw_sign(pen, graphics, i)?;
            let at = sign.place;
            pen.fill(place(at.x + 8.0, at.y - 5.0, at.width - 16.0, 7.0), 3.0, self.paint.cap)?;
            pen.fill(place(at.x + at.width * 0.55, at.y - 9.0, at.width * 0.25, 8.0), 3.0, self.paint.cap)?;
        }
        Ok(())
    }

    fn draw_train(&self, pen: &Pen, graphics: &Graphics, rails: &Pixels, engine: &Pixels, middle: f32) -> Result<()> {
        let rail = self.car_top() + 214.0;
        let wheel = |x: f32| {
            pen.turned(-middle * CAR_STEP / WHEEL, (x, rail - WHEEL), |pen| {
                pen.circle((0.0, 0.0), WHEEL, IRON)?;
                pen.circle((0.0, 0.0), WHEEL - 5.0, STEEL)?;
                pen.fill(place(3.0 - WHEEL, -2.0, 2.0 * WHEEL - 6.0, 4.0), 0.0, IRON)?;
                pen.fill(place(-2.0, 3.0 - WHEEL, 4.0, 2.0 * WHEEL - 6.0), 0.0, IRON)
            })
        };
        rails.draw(pen, 0.0, rail - 8.0 * CELL, CELL)?;
        let front = self.car_x(0) - 23.0 * ENGINE_CELL - 18.0;
        if front + CAR_STEP > 0.0 {
            engine.draw(pen, front, rail - 14.0 - engine.height as f32 * ENGINE_CELL, ENGINE_CELL)?;
            for x in [22.0, 66.0, 128.0] {
                wheel(front + x)?;
            }
            pen.fill(place(front + 158.0, rail - 34.0, 24.0, 7.0), 0.0, IRON)?;
        }
        for (i, sign) in self.signs.iter().enumerate() {
            let (x, top) = (sign.place.x, sign.place.y);
            if x >= SCREEN_WIDTH + 30.0 || x + CAR_STEP <= 0.0 {
                continue;
            }
            if i < self.signs.len() - 1 {
                pen.fill(place(x + CAR_WIDTH - 4.0, rail - 34.0, 26.0, 7.0), 0.0, IRON)?;
            }
            pen.fill(place(x + 10.0, rail - 32.0, CAR_WIDTH - 20.0, 10.0), 0.0, IRON)?;
            let (body, roof) =
                (place(x, top - 4.0, CAR_WIDTH, 190.0), place(x - 6.0, top - 14.0, CAR_WIDTH + 12.0, 14.0));
            pen.fill(body, 8.0, self.paint.cars[i % self.paint.cars.len()])?;
            pen.fill(roof, 5.0, self.paint.roof)?;
            pen.fill(place(x, top + 176.0, CAR_WIDTH, 4.0), 0.0, SHINE)?;
            for at in [46.0, 86.0, CAR_WIDTH - 86.0, CAR_WIDTH - 46.0] {
                wheel(x + at)?;
            }
            draw_picture(pen, sign, true)?;
            if i == self.chosen {
                ring(pen, place(sign.picture.x - 2.0, sign.picture.y - 2.0, 268.0, 169.0), 7.0, 3.0, WHITE)?;
            }
            let dim = ((DIM >> 24) as f32 * (1.0 - sign.growth)) as u32;
            let dim = dim << 24 | DIM & 0xffffff;
            pen.fill(place(body.x, roof.y + roof.height, body.width, body.height - 4.0), 6.0, dim)?;
            pen.fill(roof, 5.0, dim)?;
        }
        self.draw_overview(pen, graphics)
    }

    fn draw_overview(&self, pen: &Pen, graphics: &Graphics) -> Result<()> {
        let overview = self.overview();
        pen.fill(overview, 14.0, BOARD)?;
        ring(pen, overview, 14.0, 1.5, EDGE)?;
        let size = (self.icon_step() - 6.0).min(26.0);
        for (i, sign) in self.signs.iter().enumerate() {
            let at = self.icon_place(i);
            if i == self.chosen {
                pen.fill(place(at.x + 2.0, at.y, at.width - 4.0, at.height), 9.0, MARKED)?;
            }
            if let Some(icon) = &sign.icon {
                pen.icon(icon, place(middle(at) - size / 2.0, at.y + (at.height - size) / 2.0, size, size))?;
            }
        }
        let text = title(graphics, &self.signs[self.chosen], true, 9.5, overview.width - 24.0)?;
        pen.text(&text, middle(overview) - text.width / 2.0, overview.y + 57.0 - text.height / 2.0, WHITE)
    }

    /// A sign with the app's icon, the window's title and its picture.
    fn draw_sign(&self, pen: &Pen, graphics: &Graphics, index: usize) -> Result<()> {
        let sign = &self.signs[index];
        let at = sign.place;
        let (size, header) = (13.0 + 3.0 * sign.growth, sign.picture.y - at.y);
        let room = at.width - size - 18.0;
        let fits_title = room >= 24.0; // With many windows, only the icon fits.
        pen.fill(at, 10.0, BOARD)?;
        ring(pen, at, 10.0, 1.5, EDGE)?;
        draw_picture(pen, sign, fits_title)?;
        if index == self.chosen {
            ring(pen, at, 10.0, 3.0, WHITE)?;
        }
        if let Some(icon) = &sign.icon {
            let x = at.x + if fits_title { 7.0 } else { (at.width - size) / 2.0 };
            pen.icon(icon, place(x, at.y + (header - size) / 2.0 + 1.0, size, size))?;
        }
        if fits_title {
            let text = title(graphics, sign, index == self.chosen, 8.0 + 1.5 * sign.growth, room)?;
            pen.text(&text, at.x + size + 12.0, at.y + (header - text.height) / 2.0 + 1.0, WHITE)?;
        }
        Ok(())
    }

    /// Lets five bits fly from here, each a little differently.
    fn scatter(&mut self, x: f32, y: f32, speed_x: f32, speed_y: f32, size: f32, colors: &[u32]) {
        for i in 0..5 {
            let bit = Bit {
                x: x + self.spread(30.0),
                y,
                speed_x: speed_x + self.spread(25.0),
                speed_y: speed_y + self.spread(20.0),
                life: 0.8 + self.spread(0.3),
                color: colors[i % colors.len()],
                size,
            };
            self.bits.push(bit);
        }
    }

    fn spread(&self, range: f32) -> f32 {
        let mut n = self.random.get();
        n ^= n << 13;
        n ^= n >> 17;
        n ^= n << 5;
        self.random.set(n);
        (n as f32 / u32::MAX as f32 * 2.0 - 1.0) * range
    }
}

/// The dark place for the live picture, which Windows draws on top. Without one, the app's icon.
fn draw_picture(pen: &Pen, sign: &Sign, with_icon: bool) -> Result<()> {
    let at = sign.picture;
    pen.fill(at, 0.0, NO_PICTURE)?;
    match &sign.icon {
        Some(icon) if with_icon && !sign.has_picture => {
            let size = at.height * 0.45;
            pen.icon(icon, place(middle(at) - size / 2.0, at.y + (at.height - size) / 2.0, size, size))
        }
        _ => Ok(()),
    }
}

fn title(graphics: &Graphics, sign: &Sign, bold: bool, size: f32, width: f32) -> Result<Text> {
    graphics.text(&sign.title, if bold { Font::Bold } else { Font::Text }, size, width)
}

/// A line with its middle on the place's border.
fn ring(pen: &Pen, at: Place, radius: f32, thick: f32, argb: u32) -> Result<()> {
    let half = thick / 2.0;
    pen.outline(place(at.x - half, at.y - half, at.width + thick, at.height + thick), radius + half, thick, argb)
}

fn place(x: f32, y: f32, width: f32, height: f32) -> Place {
    Place { x, y, width, height }
}

fn middle(place: Place) -> f32 {
    place.x + place.width / 2.0
}

fn approach(value: f32, goal: f32, part: f32) -> f32 {
    if (goal - value).abs() < 0.004 {
        goal
    } else {
        value + (goal - value) * part
    }
}

fn rope_length(index: usize, growth: f32) -> f32 {
    ROPE_LENGTHS[index % ROPE_LENGTHS.len()] + 34.0 * growth
}

fn branch_height(x: f32) -> f32 {
    13.0 + 3.0 * (x / 26.0).sin() + if x > 150.0 { (x - 150.0) * 0.03 } else { 0.0 }
}

fn knot_height(x: f32) -> f32 {
    branch_height(x / CELL) * CELL + 8.0
}

/// The same number for the same dot every time, so that the scenery always looks alike.
fn noise(x: i32, y: i32) -> u32 {
    let n = (x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263))) as u32;
    let n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    (n ^ (n >> 16)) & 0xffff
}

/// The same three in a scene that somebody made.
fn own_scenery(design: &Design) -> Scenery {
    use crate::own_art::{stamp, width_of};
    let friend = |widest, highest| {
        let art = design.art(Part::Friend, widest, highest);
        let mut on = Canvas::new(width_of(&art), art.len() as i32);
        stamp(&mut on, design, &art, 0, art.len() as i32 - 1, 1.0);
        on
    };
    match design.alt_tab {
        AltTab::Posts => {
            let mut on = Canvas::new(232, 40);
            let land = design.land(&mut on, (0, 232), 27, 1.0);
            design.hang(&mut on, (0, 232), 28, 0.6, 1.0);
            let (tall, small) = (design.art(Part::Tall, 16, 17), design.art(Part::Small, 7, 9));
            for x in [3, 229 - width_of(&tall)] {
                design.plant(&mut on, &land, &tall, x, 1.0);
            }
            for x in [38, 104, 176] {
                design.plant(&mut on, &land, &small, x, 1.0);
            }
            Scenery::Trail { ground: Pixels::from(on), snowman: Pixels::from(friend(14, 14)), at: Spring::default() }
        }
        AltTab::Branch => {
            let mut on = Canvas::new(240, 40);
            let height = |x: i32| branch_height(x as f32).round() as i32;
            for x in 0..240 {
                let thick = (5.0 - x as f32 / 70.0).round() as i32;
                design.ink(&mut on, x, height(x), b'6', 1, thick);
                on.blend(x, height(x) + thick - 1, 0x4000_0000, 1, 1);
            }
            let small = design.art(Part::Small, 7, 8);
            for (i, x) in (0..).zip((6..236).step_by(13)) {
                let kind = match design.hanging {
                    Hanging::Icicles | Hanging::Lights => Hanging::Vines,
                    kind => kind,
                };
                let length = 5 + crate::canvas::noise(i, 6) % 6;
                design.strand(&mut on, x, height(x) + 3, length, kind);
                if i % 4 == 1 {
                    stamp(&mut on, design, &small, x + 2, height(x) - 1, 1.0);
                }
            }
            let art = design.art(Part::Friend, 12, 12);
            stamp(&mut on, design, &art, 166, height(172) - 1, 1.0);
            Scenery::Branch { blossoms: Pixels::from(on), angles: vec![] }
        }
        AltTab::Train => {
            let mut on = Canvas::new(240, 60);
            on.fill(0, 8, b't', 240, 1);
            on.fill(0, 9, b'T', 240, 1);
            design.ink(&mut on, 0, 12, b'1', 240, 1);
            design.ink(&mut on, 0, 13, b'2', 240, 2);
            design.ink(&mut on, 0, 15, b'3', 240, 45);
            for x in 0..240 {
                if x % 7 < 4 {
                    design.ink(&mut on, x, 10, b'6', 1, 2);
                }
                (15..60).filter(|y| noise(x, *y) % 9 == 0).for_each(|y| design.ink(&mut on, x, y, b'2', 1, 1));
            }
            let small = design.art(Part::Small, 7, 6);
            for x in [9, 37, 64, 98, 139, 170, 205, 229] {
                stamp(&mut on, design, &small, x, 13, 1.0);
            }
            let driver = design.art(Part::Friend, 9, 8);
            let high = driver.len() as i32;
            let mut engine = Canvas::new(23, high + ENGINE.len() as i32);
            for (row, y) in ENGINE.iter().zip(high..) {
                for (letter, x) in row.bytes().zip(0..).filter(|(letter, _)| *letter != b'.') {
                    let letter = match letter {
                        b'r' => b'9',
                        b'o' => b'F',
                        b'i' => b'w',
                        same => same,
                    };
                    design.ink(&mut engine, x, y, letter, 1, 1);
                }
            }
            stamp(&mut engine, design, &driver, 19 - width_of(&driver) / 2, high + 1, 1.0);
            Scenery::Train { rails: Pixels::from(on), engine: Pixels::from(engine), middle: Spring::default() }
        }
    }
}

fn snowy_ground() -> Pixels {
    const ICICLES: [i32; 13] = [0, 0, 1, 3, 1, 0, 0, 2, 1, 0, 0, 0, 0];
    let surface = |x: i32| (20.0 - 1.5 * (x as f32 / 11.0).sin() - 1.2 * (x as f32 / 5.0 + 2.0).sin()).round() as i32;
    let mut art = Pixels::new(232, 34);
    for x in 0..232 {
        let from_end = x.min(231 - x);
        let top = surface(x)
            + match from_end {
                0 => 4,
                1 => 2,
                2 => 1,
                _ => 0,
            };
        let bottom = 27 + if from_end < 3 { -1 } else { ICICLES[x as usize % 13] };
        for y in top..=bottom {
            art.dot(
                x,
                y,
                if y > 27 {
                    b'i'
                } else if y > 25 {
                    b's'
                } else {
                    b'w'
                },
            );
        }
    }
    art.sprite(PINE, 2, surface(6) + 1);
    art.sprite(PINE, 221, surface(225) + 1);
    art
}

fn blossoming_branch() -> Pixels {
    fn blossom(art: &mut Pixels, middle: i32, offset: i32, radius: i32) {
        let height = branch_height(middle as f32).round() as i32 + offset;
        for y in -radius..=radius {
            for x in -radius..=radius {
                let (distance, noise) = (x * x + y * y, noise(middle + x, height + y));
                if distance > radius * radius + 1 || (distance > (radius - 1) * (radius - 1) && noise % 3 == 0) {
                    continue;
                }
                let shade = (x as f32 * 0.5 + y as f32) / radius as f32 + (noise % 5) as f32 * 0.12 - 0.24;
                art.dot(
                    middle + x,
                    height + y,
                    if shade < -0.6 {
                        b'l'
                    } else if shade < 0.1 {
                        b'p'
                    } else if shade < 0.65 {
                        b'q'
                    } else {
                        b'Q'
                    },
                );
            }
        }
    }
    let mut art = Pixels::new(240, 40);
    for (i, x) in (0..).zip([18, 44, 58, 92, 110, 143, 171, 186, 214, 232]) {
        blossom(&mut art, x, -4 - i % 2 * 2, 5 + i % 3);
    }
    for x in 0..240 {
        let (thick, top) = ((5.0 - x as f32 / 70.0).round() as i32, branch_height(x as f32).round() as i32);
        for j in 0..thick {
            art.dot(
                x,
                top + j,
                if j == 0 {
                    b'a'
                } else if j < thick - 1 {
                    b'b'
                } else {
                    b'B'
                },
            );
        }
    }
    for (i, x) in (0..).zip([8, 31, 70, 101, 127, 158, 198, 223]) {
        blossom(&mut art, x, if i % 2 == 1 { 3 } else { -1 }, 3 + i % 2);
    }
    art
}

fn rails() -> Pixels {
    let mut art = Pixels::new(240, 60);
    for x in 0..240 {
        art.dot(x, 8, b't');
        art.dot(x, 9, b'T');
        if x % 7 < 4 {
            art.dot(x, 10, b'b');
            art.dot(x, 11, b'B');
        }
        art.dot(x, 12, b'g');
        for y in 13..60 {
            let noise = noise(x, y);
            art.dot(
                x,
                y,
                if y < 15 {
                    if noise % 3 == 0 {
                        b'g'
                    } else {
                        b'G'
                    }
                } else if noise % 7 == 0 {
                    b'D'
                } else {
                    b'd'
                },
            );
        }
    }
    for x in [9, 37, 64, 98, 139, 170, 205, 231] {
        art.sprite(FLOWER, x, 13);
    }
    art
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [SceneKind; 3] = [SceneKind::Snow, SceneKind::CherryBlossom, SceneKind::Grass];

    fn scene(kind: SceneKind, count: usize) -> SwitchScene {
        let signs = (0..count).map(|i| Sign::new(Window(i as isize), format!("Window {i}"), None)).collect();
        SwitchScene::new(&kind.into(), signs, 0, 600.0)
    }

    fn frames_until_still(scene: &mut SwitchScene) -> i32 {
        (1..600).find(|_| !scene.advance(1.0 / 60.0, true)).expect("it never stands still")
    }

    #[test]
    fn comes_to_rest_with_the_chosen_sign_large() {
        for kind in KINDS {
            let mut scene = scene(kind, 5);
            assert!(frames_until_still(&mut scene) < 60);
            scene.choose(3);
            frames_until_still(&mut scene);
            assert_eq!((scene.presence, scene.signs[3].growth, scene.signs[0].growth), (1.0, 1.0, 0.0));
            let picture = scene.signs[3].picture;
            assert!((picture.width / picture.height - 1.6).abs() < 0.01 && picture.width > 230.0, "{picture:?}");
        }
    }

    #[test]
    fn signs_stay_on_the_screen_and_apart() {
        for kind in [SceneKind::Snow, SceneKind::CherryBlossom] {
            for count in [1, 2, 7, 25] {
                let scene = scene(kind, count);
                let ends: Vec<f32> =
                    scene.signs.iter().flat_map(|sign| [sign.place.x, sign.place.x + sign.place.width]).collect();
                assert!(
                    ends.is_sorted() && ends[0] >= 0.0 && *ends.last().unwrap() <= SCREEN_WIDTH,
                    "{count}: {ends:?}"
                );
            }
        }
    }

    #[test]
    fn finds_the_sign_under_the_mouse() {
        for kind in KINDS {
            let scene = scene(kind, 4);
            let at = scene.signs[1].place;
            assert_eq!(scene.sign_at(at.x + 5.0, at.y + 5.0), Some(1));
            assert_eq!(scene.sign_at(5.0, 599.0), None);
        }
    }

    #[test]
    fn without_animations_it_is_there_at_once() {
        let mut scene = scene(SceneKind::CherryBlossom, 3);
        scene.choose(2);
        assert!(!scene.advance(0.016, false));
        assert_eq!((scene.presence, scene.signs[2].growth), (1.0, 1.0));
    }
}
