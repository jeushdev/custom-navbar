//! The pictures of the status bar and its panel. Each shows a reading as something that lives in the scene. The tick
//! counts up while things may move.
use crate::canvas::{noise, round, Canvas};
use crate::design::Theme;
use crate::scene::SceneKind::{self, *};
use std::f64::consts::PI;

pub type Sprite = &'static [&'static str];
const SNOWMAN: Sprite = &[
    "...kkkk...",
    "...kkkk...",
    "..kkkkkk..",
    "...wwww...",
    "..wkwwkw..",
    "..wwoooo..",
    "..rrrrrr..",
    ".wwwwrrws.",
    ".wwkwrrws.",
    "wwwwwwwwws",
    "wwwkwwwwss",
    "wwwwwwwwss",
    ".wwwwwwss.",
];
const BOLT: Sprite = &["..y", ".y.", "yyy", ".y.", "y.."];
const BELL: Sprite = &["...y...", "..yyy..", ".ywyyy.", ".yyyyy.", ".yyyyy.", "yyyyyyy", "...o..."];
const BIRD: Sprite = &["...rrr.", "..rrkro", "..rrrr.", ".rcrr..", "rrcc...", "...k..."];
const CHIME: Sprite = &["...k...", "..iii..", ".iwiii.", ".iiiii.", "...k...", "...p...", "...p..."];
const PINE: Sprite = &["...w...", "..wee..", ".weeee.", "..eee..", ".weeee.", "weeeeee", "...b..."];
const FLOWER: Sprite = &[".r.", "ryr", ".r.", ".G.", "GG."];
const SMALL_CHERRY: Sprite = &["..pp..", ".pqppp", "pppqpp", ".pppq.", "..bb..", "..b..."];
const SNOWBALL: Sprite = &[".www.", "wwwww", "wwwws", "wwwss", ".sss."];
const LADYBUG: Sprite = &[".rrr.", "rkrkr", "rrkrr", "rkrkr", ".kkk."];
const BLOSSOM: Sprite = &[".p.p.", "ppppp", ".pyp.", "ppppp", ".p.p."];

// What the panel can open, as things to put on a shelf. Each is up to 14 wide and 12 high.
pub const WIFI: Sprite = &[
    "....wwwwww....",
    "..wwwwwwwwww..",
    ".wwws....swww.",
    "www........www",
    ".....wwww.....",
    "...wwwwwwww...",
    "...wws..sww...",
    "..............",
    "......yy......",
    ".....yyyy.....",
    "......oo......",
    "..............",
];
pub const BLUETOOTH: Sprite = &[
    "..uuuuuu..",
    ".uuuwuuuu.",
    "uuuuwwuuuu",
    "uuwuwuwuuu",
    "uuuwwwuuuu",
    "uuuuwuuuuU",
    "uuuwwwuuuU",
    "uuwuwuwuUU",
    "uuuuwwuuUU",
    ".uuuwuuUU.",
    "..uuUUUU..",
];
pub const USB: Sprite = &[
    "..wwwwww..",
    "..wkwwks..",
    "..wkwwks..",
    "..wwwwws..",
    ".rrrrrrrR.",
    ".rwrrrrrR.",
    ".rwrrrrrR.",
    ".rrrrrrrR.",
    ".rrrrrrrR.",
    ".rrrrrrRR.",
    "..rrrrRR..",
];
pub const HEADPHONES: Sprite = &[
    "....wwwwww....",
    "..www....www..",
    ".ww........ww.",
    ".w..........w.",
    ".w..........w.",
    "ppq........ppq",
    "pppq......pppq",
    "pppq......pppq",
    "pppq......pppq",
    "pppq......pppq",
    ".pq........pq.",
];
pub const CAST: Sprite = &[
    "wwwwwwwwwwwwww",
    "wUUUUUUUUUUUUs",
    "wUUUUUUUUUUUUs",
    "wyyyyUUUUUUUUs",
    "wUUUUyUUUUUUUs",
    "wyyUUUyUUUUUUs",
    "wUUyUUyUUUUUUs",
    "wyUyUUyUUUUUUs",
    "wsssssssssssss",
    "......tt......",
    "....tttttt....",
];
pub const LANGUAGE: Sprite = &[
    ".wwwwwwww.....",
    "wwwwkkwwww....",
    "wwwkwwkwww....",
    "wwwkkkkwwwooo.",
    "wwwkwwkwwooooo",
    "wwwkwwkwwocooo",
    ".wwwwwwwoocccc",
    "..ww.oooooocoo",
    "..w..ooooococo",
    "......oooooooo",
    "...........oo.",
    "............o.",
];
pub const BATTERY_SAVER: Sprite = &[
    ".........gg...",
    "......gggg....",
    ".....ggGgg....",
    ".....gGgg.....",
    "wwwwwGwwwwww..",
    "w..........w..",
    "w.ggg.ggg..www",
    "w.ggg.ggg..www",
    "w.GGG.GGG..www",
    "w..........w..",
    "ssssssssssss..",
];
pub const LAMP: Sprite = &[
    "....yyyyyy....",
    "....yyyyyo....",
    "...yyyyyyoo...",
    "...yyyyyyoo...",
    "..yyyyyyyyoo..",
    "..oooooooooo..",
    "......aa......",
    "......aa......",
    "......aa......",
    "......aa......",
    "....aaaaaa....",
];
pub const SLIDERS: Sprite = &[
    "...yy.........",
    "wwwyywwwwwwwww",
    "...oo.........",
    "..............",
    ".........gg...",
    "wwwwwwwwwggwww",
    ".........GG...",
    "..............",
    ".....pp.......",
    "wwwwwppwwwwwww",
    ".....qq.......",
    "..............",
];
pub const MOON: Sprite = &[
    "...yyyy...www.",
    "..yyyy......w.",
    ".yyyy......w..",
    ".yyyy.....www.",
    "yyyyy.........",
    "yyyyy.........",
    "yyyyyy......o.",
    ".yyyyyyy..yyo.",
    ".yyyyyyyyyyo..",
    "..yyyyyyyoo...",
    "....ooooo.....",
];

/// A snowman that melts, a flower that wilts or a cherry tree that loses its blossoms. It is 18 wide with its puddle or
/// fallen petals, and stands on the bottom row.
pub fn battery(on: &mut Canvas, theme: &Theme, left: i32, bottom: i32, charge: f64, plugged_in: bool, tick: i32) {
    let scene = match theme {
        Theme::Ready(kind) => *kind,
        Theme::Own(design) => return design.battery(on, left, bottom, charge, plugged_in, tick),
    };
    let (x, y) = (left + 4, bottom);
    match scene {
        Snow => {
            let (melted, puddle) = (round((1.0 - charge) * 8.0).min(6), round((1.0 - charge) * 4.0));
            if puddle > 0 {
                on.fill(x - puddle, y, b'i', 10 + puddle * 2, 1);
            }
            let rows: Vec<&str> = SNOWMAN[..6].iter().chain(&SNOWMAN[6 + melted as usize..]).copied().collect();
            on.sprite(&rows, x, y - (puddle > 0) as i32);
            if charge < 0.6 && !plugged_in && tick % 6 < 3 {
                on.fill(x + 1, y - 3, b'i', 1, 1);
            }
        }
        Grass if charge < 0.3 => wilted_flower(on, x, y, charge < 0.15),
        Grass => {
            let height = 3 + round(charge * 5.0);
            on.fill(x + 4, y - height, b'G', 1, height + 1);
            on.fill(x + 2, y - 2, b'g', 2, 1);
            on.fill(x + 5, y - 3, b'g', 2, 1);
            on.fill(x + 2, y - height - 2, b'y', 5, 3);
            on.fill(x + 3, y - height - 3, b'y', 3, 5);
            on.fill(x + 3, y - height - 2, b'o', 3, 3);
        }
        CherryBlossom => cherry_tree(on, x, y, charge),
    }
    if plugged_in {
        on.sprite(BOLT, left + 15, bottom - 4);
    }
}

fn wilted_flower(on: &mut Canvas, x: i32, y: i32, nearly_gone: bool) {
    let (petal, middle, head) = if nearly_gone { (b'd', b'd', b'D') } else { (b'y', b'o', b'd') };
    on.fill(x + 3, y - 7, b'd', 1, 5);
    on.fill(x + 3, y - 2, b'G', 1, 3);
    on.fill(x + 4, y - 8, b'd', 3, 1);
    on.fill(x + 7, y - 7, b'd', 1, 1);
    on.fill(x + 6, y - 6, head, 3, 2);
    on.fill(x + 5, y - 5, petal, 1, 2);
    on.fill(x + 9, y - 5, petal, 1, 2);
    on.fill(x + 7, y - 4, middle, 1, 2);
    on.fill(x + 1, y - 2, b'd', 2, 1);
    for fallen in if nearly_gone { &[0, 8, 6][..] } else { &[0, 8] } {
        on.fill(x + fallen, y, b'y', 1, 1);
    }
}

fn cherry_tree(on: &mut Canvas, x: i32, y: i32, charge: f64) {
    on.fill(x + 4, y - 6, b'b', 2, 7);
    on.fill(x + 2, y - 6, b'b', 2, 1);
    on.fill(x + 6, y - 7, b'b', 2, 1);
    on.fill(x + 3, y, b'b', 4, 1);
    let mut blossoms: Vec<(i32, i32, i32)> = (0..7)
        .flat_map(|row| (0..10).map(move |column| (column, row, (column * 7 + row * 13) % 17)))
        .filter(|(column, row, _)| (*column as f64 - 4.5).powi(2) / 24.0 + (*row as f64 - 3.0).powi(2) / 11.0 <= 1.0)
        .collect();
    blossoms.sort_by_key(|(_, _, order)| *order);
    let left = round(blossoms.len() as f64 * charge) as usize;
    for (column, row, order) in blossoms.into_iter().take(left) {
        on.fill(
            x + column,
            y - 12 + row,
            if order % 4 == 0 {
                b'q'
            } else if row < 2 {
                b'l'
            } else {
                b'p'
            },
            1,
            1,
        );
    }
    if charge < 0.95 {
        for fallen in [1, 8, 3].into_iter().take(((1.0 - charge) * 3.0).ceil() as usize) {
            on.fill(x + fallen, y, b'q', 1, 1);
        }
    }
}

/// A campfire, a jar of fireflies or a stone lantern that fades. It is 10 wide and 12 high.
pub fn glow(on: &mut Canvas, theme: &Theme, x: i32, bottom: i32, left: f64, tick: i32) {
    let scene = match theme {
        Theme::Ready(kind) => *kind,
        Theme::Own(design) => return design.glow(on, x, bottom, left, tick),
    };
    let y = bottom;
    match scene {
        Snow => {
            on.fill(x + 1, y, b'b', 8, 1);
            on.fill(x + 2, y - 1, b'D', 6, 1);
            let height = left * 8.0;
            for j in (0..).take_while(|j| (*j as f64) < height) {
                let up = j as f64 / height;
                let half = (2.4 * (1.0 - up) * (0.75 + 0.6 * (up * 3.1).sin())).max(0.5);
                let sway = (tick as f64 * 0.7 + j as f64 * 0.8).sin() * up * 1.3;
                let mut i = (-half).ceil();
                while i <= half {
                    let ink = if i.abs() < half * 0.45 && up < 0.55 {
                        b'w'
                    } else if i.abs() < half * 0.75 && up < 0.75 {
                        b'y'
                    } else {
                        b'o'
                    };
                    on.fill(x as f64 + 4.5 + i + sway, y - 2 - j, ink, 1, 1);
                    i += 1.0;
                }
            }
        }
        Grass => {
            on.fill(x + 2, y - 10, b'd', 6, 2);
            on.fill(x + 1, y - 8, b'x', 8, 9);
            on.fill(x + 1, y - 8, b'i', 1, 9);
            on.fill(x + 8, y - 8, b'i', 1, 9);
            on.fill(x + 1, y, b'i', 8, 1);
            for i in 0..round(left * 8.0) {
                if (tick + i * 5) % 18 > 2 {
                    on.fill(x + 2 + (i * 5 + (tick + i * 9) / 16) % 6, y - 6 + (i * 3 + tick / 8) % 6, b'y', 1, 1);
                }
            }
        }
        CherryBlossom => {
            let light = round(left * 5.0);
            on.fill(x + 4, y - 11, b't', 2, 1);
            on.fill(x + 2, y - 10, b't', 6, 1);
            on.fill(x + 1, y - 9, b't', 8, 1);
            on.fill(x + 2, y - 8, b'k', 6, 5);
            on.fill(x + 3, y - 3 - light, b'y', 4, light);
            if light > 1 {
                on.fill(x + 4, y - 2 - light + tick / 4 % 2, b'w', 2, 1);
            }
            on.fill(x + 1, y - 3, b't', 8, 1);
            on.fill(x + 4, y - 2, b't', 2, 2);
            on.fill(x + 2, y, b't', 6, 1);
        }
    }
}

/// Four pines, flowers or bamboo stalks from low to high, as many of them alive as the signal has bars. It is 15 wide.
pub fn signal(on: &mut Canvas, theme: &Theme, bottom: i32, bars: i32) {
    let scene = match theme {
        Theme::Ready(kind) => *kind,
        Theme::Own(design) => return design.signal(on, bottom, bars),
    };
    for (i, height) in (0..).zip([3, 5, 7, 10]) {
        let (x, alive, top) = (i * 4, i < bars, bottom - height + 1);
        let or_faint = |ink| if alive { ink } else { b'x' };
        match scene {
            Snow => {
                for j in 0..height {
                    let wide = j % 2 == 1;
                    on.fill(x + !wide as i32, top + j, or_faint(b'e'), if wide { 3 } else { 1 }, 1);
                }
                if alive {
                    on.fill(x + 1, top, b'w', 1, 1);
                }
            }
            Grass => {
                on.fill(x + 1, top + 1, or_faint(b'G'), 1, height - 1);
                on.fill(x, top, or_faint(b'r'), 3, 1);
                if alive {
                    on.fill(x + 1, top - 1, b'r', 1, 3);
                    on.fill(x + 1, top, b'y', 1, 1);
                }
            }
            CherryBlossom => {
                for j in 0..height {
                    on.fill(x, bottom - j, or_faint(if j % 3 == 2 { b'G' } else { b'g' }), 2, 1);
                }
                if alive {
                    on.fill(x + 2, top + 1, b'g', 1, 1);
                }
            }
        }
    }
}

/// A bell, a singing bird or a wind chime, with up to three waves of sound. It is 14 wide.
pub fn volume(on: &mut Canvas, theme: &Theme, bottom: i32, percent: i32, tick: i32) {
    let scene = match theme {
        Theme::Ready(kind) => *kind,
        Theme::Own(design) => return design.volume(on, bottom, percent, tick),
    };
    let sways = percent > 0 && scene != Grass;
    let sprite = match scene {
        Snow => BELL,
        Grass => BIRD,
        CherryBlossom => CHIME,
    };
    on.sprite(sprite, if sways { round((tick as f64 / 3.0).sin() * 0.6) } else { 0 }, bottom);
    let waves = match percent {
        0 => 0,
        1..34 => 1,
        34..67 => 2,
        _ => 3,
    };
    for i in 0..3 {
        on.fill(8 + i * 2, bottom - 3 - i, if i < waves { b'w' } else { b'x' }, 1, 1 + i * 2);
    }
}

/// The sky at this hour of the day, with the sun or the moon crossing it, over the whole picture.
pub fn sky(on: &mut Canvas, hour: f64, size: i32) {
    const SUNRISE: f64 = 6.0;
    const SUNSET: f64 = 18.5;
    let (width, height) = (on.width, on.height);
    let colors = match hour {
        h if !(5.0..20.0).contains(&h) => [0xff1d2447, 0xff2c3560, 0xff454a7c],
        h if h < 8.0 => [0xff6b6fa8, 0xffc98fa9, 0xfff3c39b],
        h if h < 17.0 => [0xff4a90cf, 0xff79b3de, 0xffb9dcec],
        _ => [0xff4d4a86, 0xffb56d8d, 0xfff0a37c],
    };
    for (i, color) in (0..).zip(colors) {
        on.fill_color(0, i * height / 3, color, width, height);
    }
    if !(5.0..19.0).contains(&hour) {
        for i in 0..width * height / 60 {
            on.fill(noise(i, 3) % width, noise(i, 8) % (height * 3 / 5).max(1), b'w', 1, 1);
        }
    }

    let is_day = (SUNRISE..SUNSET).contains(&hour);
    let across = if is_day {
        (hour - SUNRISE) / (SUNSET - SUNRISE)
    } else {
        (hour + 24.0 - SUNSET) % 24.0 / (24.0 - SUNSET + SUNRISE)
    };
    let (left, top) =
        (1.0 + across * (width - size - 2) as f64, height as f64 * 0.62 - (across * PI).sin() * height as f64 * 0.5);
    let (middle, size_f) = ((size - 1) as f64 / 2.0, size as f64);
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f64 - middle, y as f64 - middle);
            let inside = dx.powi(2) + dy.powi(2) <= size_f * size_f / 4.0;
            let shadow =
                !is_day && (dx - size_f * 0.35).powi(2) + (dy + size_f * 0.15).powi(2) <= (size_f * 0.42).powi(2);
            if inside && !shadow {
                on.fill(round(left) + x, round(top) + y, if is_day { b'y' } else { b'c' }, 1, 1);
            }
        }
    }
}

/// The battery's picture at the top of the panel, standing in its scene.
pub fn battery_scene(on: &mut Canvas, theme: &Theme, charge: f64, plugged_in: bool, hour: f64, tick: i32) {
    let scene = match theme {
        Theme::Ready(kind) => *kind,
        Theme::Own(design) => return design.battery_scene(on, charge, plugged_in, hour, tick),
    };
    const GROUND: i32 = 24;
    sky(on, hour, 7);
    let (width, height) = (on.width, on.height);
    let layers = match scene {
        Snow => b"wss",
        Grass => b"gGd",
        CherryBlossom => b"pqG",
    };
    for x in 0..width {
        let top = GROUND + round(0.7 * (x as f64 / 7.0).sin());
        for (down, ink) in (0..).zip(layers) {
            on.fill(x, top + down, *ink, 1, height);
        }
    }
    let beside = standing_thing(scene);
    on.sprite(beside, 6, GROUND);
    on.sprite(beside, width - 14, GROUND);
    battery(on, theme, width / 2 - 9, GROUND, charge, plugged_in, tick);
}

fn standing_thing(scene: SceneKind) -> Sprite {
    match scene {
        Snow => PINE,
        Grass => FLOWER,
        CherryBlossom => SMALL_CHERRY,
    }
}

/// A switch of 14 by 7, with a snowball, a ladybug or a blossom as its knob.
pub fn switch(on: &mut Canvas, theme: &Theme, is_on: bool, accent: u32) {
    let scene = match theme {
        Theme::Ready(kind) => *kind,
        Theme::Own(design) => return design.switch(on, is_on, accent),
    };
    on.fill_color(1, 2, if is_on { 0x99000000 | accent & 0xffffff } else { 0x38ffffff }, 12, 3);
    on.sprite(
        match scene {
            Snow => SNOWBALL,
            Grass => LADYBUG,
            CherryBlossom => BLOSSOM,
        },
        if is_on { 9 } else { 0 },
        5,
    );
}

/// The volume as a snowball that grows as it rolls, a caterpillar that gets longer or a branch that blossoms.
pub fn volume_slider(on: &mut Canvas, theme: &Theme, value: f64) {
    let scene = match theme {
        Theme::Ready(kind) => *kind,
        Theme::Own(design) => return design.volume_slider(on, slider_end(on, value)),
    };
    let (width, end) = (on.width, slider_end(on, value));
    match scene {
        Snow => {
            on.fill(0, 8, b'x', width, 1);
            on.fill(0, 8, b'w', end, 1);
            on.fill(0, 9, b's', end, 1);
            let radius = 1.0 + value * 2.9;
            for y in -4..=4 {
                for x in -4..=4 {
                    if (x * x + y * y) as f64 <= radius * radius + 0.4 {
                        on.fill(
                            end + x,
                            8.0 - radius + y as f64,
                            if (x + y) as f64 > radius * 0.8 { b's' } else { b'w' },
                            1,
                            1,
                        );
                    }
                }
            }
        }
        Grass => {
            on.fill(0, 9, b'G', width, 1);
            for x in 0..end - 1 {
                on.fill(x, if x % 6 < 3 { 5 } else { 6 }, if x / 2 % 2 == 1 { b'g' } else { b'G' }, 1, 3);
            }
            on.fill(end - 1, 4, b'g', 4, 5);
            on.fill(end + 1, 5, b'k', 1, 1);
            on.fill(end, 2, b'k', 1, 2);
            on.fill(end + 2, 2, b'k', 1, 2);
        }
        CherryBlossom => {
            let wave = |x: i32| round((x as f64 / 7.0).sin());
            for x in 0..width {
                on.fill(x, 7 + wave(x), b'b', 1, if x % 5 == 0 { 2 } else { 1 });
            }
            for x in (2..width - 2).step_by(6) {
                let y = 6 + wave(x);
                if x > end {
                    on.fill(x, y, b'Q', 1, 1);
                    continue;
                }
                on.fill(x - 1, y - 3, b'p', 3, 4);
                on.fill(x - 2, y - 2, b'p', 5, 2);
                on.fill(x - 1, y - 3, b'l', 2, 1);
                on.fill(x + 1, y, b'q', 1, 1);
                on.fill(x, y - 1, b'q', 1, 1);
            }
            on.fill(end - 1, 2, b'l', 3, 3);
            on.fill(end, 3, b'y', 1, 1);
        }
    }
}

/// The brightness as a sun that grows and gets its rays.
pub fn brightness_slider(on: &mut Canvas, value: f64) {
    let (width, end, radius) = (on.width, slider_end(on, value), 1 + round(value * 1.4));
    on.fill(0, 9, b'x', width, 1);
    on.fill(0, 9, b'y', end, 1);
    if value > 0.12 {
        for i in 0..8 {
            let (sin, cos) = (i as f64 * PI / 4.0).sin_cos();
            let reach = radius as f64 + 1.4;
            on.fill(end + round(cos * reach), 4 + round(sin * reach), b'y', 1, 1);
        }
    }
    for y in -radius..=radius {
        for x in -radius..=radius {
            if ((x * x + y * y) as f64) < (radius * radius) as f64 + 0.5 {
                on.fill(end + x, 4 + y, if ((x + y) as f64) < -radius as f64 * 0.7 { b'w' } else { b'y' }, 1, 1);
            }
        }
    }
}

/// Where the knob is. It keeps clear of both ends.
fn slider_end(on: &Canvas, value: f64) -> i32 {
    4 + round(value * (on.width - 9) as f64)
}

/// The value of a slider this many art pixels wide, at this place on it.
pub fn slider_value(columns: i32, at: f64) -> f64 {
    ((at - 4.0) / (columns - 9) as f64).clamp(0.0, 1.0)
}

pub const ROOM_ABOVE: i32 = 16;
pub const ROOM_BELOW: i32 = 13;
pub const OVERHANG: i32 = 4;

/// Snow, grass or petals along the top edge of a card. The edge is on row ROOM_ABOVE, and things stand on it if there is
/// a place for them.
pub fn standing_edge(on: &mut Canvas, theme: &Theme, with_things: bool) {
    let scene = match theme {
        Theme::Ready(kind) => *kind,
        Theme::Own(design) => return design.standing_edge(on, ROOM_ABOVE, with_things),
    };
    const EDGE: i32 = ROOM_ABOVE;
    const ICICLES: [i32; 13] = [0, 0, 1, 2, 1, 0, 0, 0, 1, 0, 0, 0, 0];
    const STEPS: [i32; 10] = [2, 4, 4, 2, 2, 4, 2, 2, 5, 2];
    let width = on.width;
    let mut surface = vec![0; width as usize];
    for x in 0..width {
        let from_end = x.min(width - 1 - x);
        let wave = |long: f64, start: f64| (x as f64 / long + start).sin();
        match scene {
            Snow => {
                let rounding = match from_end {
                    0 => 4,
                    1 => 2,
                    2 => 1,
                    _ => 0,
                };
                let top =
                    (EDGE - 1).min(round(EDGE as f64 - 2.0 - 1.2 * wave(9.0, 0.0) - 0.8 * wave(4.0, 2.0))) + rounding;
                surface[x as usize] = top;
                for y in top..=EDGE + if from_end < 3 { 0 } else { ICICLES[x as usize % ICICLES.len()] } {
                    on.fill(
                        x,
                        y,
                        if y > EDGE {
                            b'i'
                        } else if y == EDGE {
                            b's'
                        } else {
                            b'w'
                        },
                        1,
                        1,
                    );
                }
            }
            Grass => {
                if from_end < 2 {
                    continue;
                }
                let top = EDGE + 1 - STEPS[x as usize / 8 % STEPS.len()];
                surface[x as usize] = top;
                for y in top..=EDGE + 1 {
                    on.fill(
                        x,
                        y,
                        if y == top {
                            b'g'
                        } else if y == top + 1 {
                            b'G'
                        } else if (x * 5 + y * 3) % 7 == 0 {
                            b'D'
                        } else {
                            b'd'
                        },
                        1,
                        1,
                    );
                }
                if x * 13 % 7 == 0 {
                    on.fill(x, top - 1 - x % 2, b'g', 1, 1 + x % 2);
                }
            }
            CherryBlossom => {
                let top = EDGE - (from_end / 2).min(round(3.0 * (0.6 + 0.4 * wave(11.0, 0.0))));
                surface[x as usize] = top;
                for y in top..=EDGE {
                    on.fill(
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
                        1,
                        1,
                    );
                }
                if noise(x, 5) % 9 == 0 {
                    on.fill(x, EDGE + 1 + noise(x, 6) % 2, b'p', 1, 1);
                }
            }
        }
    }
    if !with_things || width < 40 {
        return;
    }
    let thing = standing_thing(scene);
    for x in [8, width - 16] {
        let ground = surface[x as usize + thing[0].len() / 2];
        on.sprite(thing, x, ground + if scene == Snow { 1 } else { -1 });
    }
}

/// Things beside each other on a shelf with snow, grass or petals. Each has the same room.
pub fn shelf(on: &mut Canvas, theme: &Theme, things: &[Sprite], room_for: i32) {
    for (thing, i) in things.iter().zip(0..) {
        let middle = (2 * i + 1) * on.width / (2 * room_for);
        on.sprite(thing, middle - thing[0].len() as i32 / 2, ROOM_ABOVE - 4);
    }
    standing_edge(on, theme, false);
}

/// Icicles, vines or blossoms that hang from the bottom edge of a card at the top of the screen.
pub fn hanging_edge(on: &mut Canvas, theme: &Theme) {
    let scene = match theme {
        Theme::Ready(kind) => *kind,
        Theme::Own(design) => return design.hang(on, (0, on.width), 0, 0.62, 1.0),
    };
    const ICICLES: [i32; 19] = [2, 4, 6, 3, 1, 2, 5, 3, 1, 1, 3, 5, 7, 4, 2, 1, 2, 3, 2];
    for x in 3..on.width - 3 {
        match scene {
            Snow => {
                let length = round(ICICLES[x as usize % ICICLES.len()] as f64 * 0.7);
                for y in 0..=length {
                    on.fill(
                        x,
                        y,
                        if y == 0 {
                            b's'
                        } else if y == length && length > 3 {
                            b'w'
                        } else {
                            b'i'
                        },
                        1,
                        1,
                    );
                }
            }
            Grass => {
                on.fill(x, 0, b'G', 1, 1);
                on.fill(x, 1, if x % 3 == 0 { b'g' } else { b'G' }, 1, 1);
                if noise(x, 1) % 5 == 0 {
                    for y in 0..3 + noise(x, 2) % 5 {
                        on.fill(
                            x + round(0.8 * (y as f64 / 2.0 + x as f64).sin()),
                            2 + y,
                            if y % 3 == 1 { b'g' } else { b'G' },
                            1,
                            1,
                        );
                    }
                }
                if x % 17 == 9 {
                    on.fill(x, 2, b'G', 1, 7);
                    on.sprite(&FLOWER[..3], x - 1, 10);
                }
            }
            CherryBlossom => {
                on.fill(x, 0, if x % 9 < 7 { b'b' } else { b'B' }, 1, 1);
                if x % 4 != 2 {
                    continue;
                }
                let length = 3 + noise(x, 4) % 8;
                for y in 0..length {
                    for side in if y < length / 3 { -1 } else { 0 }..=(y < length * 2 / 3) as i32 {
                        if noise(x + side, y) % 6 != 0 {
                            on.fill(x + side, 1 + y, b"plqp"[(noise(x + side, y + 9) % 4) as usize], 1, 1);
                        }
                    }
                }
            }
        }
    }
}
