//! The pictures of the desktop widgets in a scene that somebody made. They show the same as those in `widget_art.rs`, with
//! the friend, the tall thing and the small thing of the scene.
use crate::canvas::{noise, round, Canvas};
use crate::design::{Design, Drawing, Part};
use crate::own_art::{part_of, stamp, stamp_faint, width_of, FAINT, FULL};
use crate::widget_art::{Load, Look, Mood, DAY, EDGE_ABOVE, HABIT_DAYS, WIDE};

const LOW: f64 = 0.5;

/// The scenery on a widget's top edge, with other things for each variant. Finished tasks grow on it.
pub fn edge(on: &mut Canvas, design: &Design, tasks: Option<usize>, variant: i32, growth: f64) {
    let width = on.width;
    let land = design.land(on, (0, width), EDGE_ABOVE, growth);
    let grown = part_of(growth, 0.4, 1.0);
    let small = design.art(Part::Small, 7, 9);
    if let Some(tasks) = tasks {
        for x in (0..tasks as i32).map(|i| 6 + i * 11).take_while(|x| x + 7 <= width) {
            design.plant(on, &land, &small, x, grown);
        }
        return;
    }
    let tall = design.art(Part::Tall, 14, 13);
    let friend = design.art(Part::Friend, 14, 12);
    match variant.rem_euclid(3) {
        0 => {
            design.plant(on, &land, &tall, width - width_of(&tall) - 6, grown);
            design.plant(on, &land, &small, round(width as f64 * 0.3), grown);
        }
        1 => {
            design.plant(on, &land, &tall, 6, grown);
            design.plant(on, &land, &small, width - width_of(&small) - 9, grown);
        }
        _ => {
            design.plant(on, &land, &friend, width - width_of(&friend) - 8, grown);
            design.plant(on, &land, &small, 9, grown);
        }
    }
}

/// The friend walks along the song and leaves small things behind.
pub fn music(on: &mut Canvas, design: &Design, look: &Look, song: f64, playing: bool) {
    let land = design.low_land(on, (0, WIDE), 15, LOW);
    let (friend, small) = (design.art(Part::Friend, 11, 10), design.art(Part::Small, 5, 5));
    let at = round(song.clamp(0.0, 1.0) * (WIDE - width_of(&friend)) as f64);
    for x in (1..at - 2).step_by(width_of(&small) as usize + 2) {
        design.plant(on, &land, &small, x, 1.0);
    }
    let step = (playing && look.tick() % 6 < 3) as i32;
    stamp(on, design, &friend, at, land.at(at + 4) - step, 1.0);
    if playing {
        for i in 0..2 {
            let up = (look.tick() as f64 / 2.0 + i as f64 * 7.0) % 14.0;
            // Notes go up on the side that has room.
            let side = if at > WIDE / 2 { at - 6 - i * 3 } else { at + width_of(&friend) + 1 + i * 3 };
            let x = side as f64 + up * 0.3;
            design.ink(on, x, 7.0 - up * 0.5, b'y', 2, 1);
            design.ink(on, x + 1.0, 5.0 - up * 0.5, b'y', 1, 2);
        }
    }
}

/// The tall thing goes up dot by dot, and the friend helps.
pub fn focus(on: &mut Canvas, design: &Design, look: &Look, done: f64, running: bool) {
    let land = design.low_land(on, (0, WIDE), 31, LOW);
    let (tall, friend) = (design.art(Part::Tall, 16, FULL), design.art(Part::Friend, 14, 14));
    let left = (WIDE - width_of(&tall)) / 2 + 4;
    let top = land.at(left + width_of(&tall) / 2) - tall.len() as i32;
    let dots: Vec<(i32, i32, u8)> = (top..top + tall.len() as i32)
        .zip(&tall)
        .rev()
        .flat_map(|(y, row)| (left..).zip(row).map(move |(x, letter)| (x, y, *letter)))
        .filter(|(.., letter)| *letter != b'.')
        .collect();
    let laid = (dots.len() as f64 * done.clamp(0.0, 1.0)) as usize;
    for (i, (x, y, letter)) in dots.iter().enumerate() {
        on.fill_color(*x, *y, if i < laid { design.color(*letter) } else { FAINT }, 1, 1);
    }
    let works = running && done < 1.0;
    stamp(on, design, &friend, 5, land.at(11) - (works && look.tick() % 8 < 4) as i32, 1.0);
    if let Some((x, y, _)) = dots.get(laid).filter(|_| works) {
        design.ink(on, *x, y - 1, b'y', 1, 1);
    }
}

pub fn buddy(on: &mut Canvas, design: &Design, look: &Look, mood: Mood) {
    let land = design.low_land(on, (0, WIDE), 25, LOW);
    let (tall, small) = (design.art(Part::Tall, 14, 17), design.art(Part::Small, 7, 9));
    design.plant(on, &land, &tall, WIDE - width_of(&tall) - 2, 1.0);
    design.plant(on, &land, &small, 4, 1.0);
    let mut friend = design.art(Part::Friend, 14, 14);
    if mood.asleep || look.tick() % 34 < 2 {
        close_eyes(&mut friend);
    }
    let (wide, high) = (width_of(&friend), friend.len() as i32);
    let hop = if mood.hop > 0 { round((mood.hop as f64 / 3.0).sin().abs() * 6.0) } else { 0 };
    let x = 27 - wide / 2 + mood.looks;
    let bottom = land.at(27) - hop;
    stamp(on, design, &friend, x, bottom, 1.0);
    if mood.hop > 0 {
        let y = bottom - high - 3 + (mood.hop >> 3);
        design.ink(on, 26, y, b'f', 1, 2);
        design.ink(on, 28, y, b'f', 1, 2);
        design.ink(on, 27, y + 1, b'f', 1, 2);
    } else if mood.asleep {
        for i in 0..3 {
            let up = (look.tick() as f64 / 3.0 + i as f64 * 7.0) % 21.0;
            let y = (bottom - high + 2) as f64 - up / 2.0;
            design.ink(on, (x + wide) as f64 + up / 3.0, y, b'w', if up > 10.0 { 2 } else { 1 }, 1);
        }
    }
}

/// Dark dots in the upper half are eyes, unless there are so many that they are something else, such as a helmet.
fn close_eyes(friend: &mut Drawing) {
    let half = friend.len().div_ceil(2);
    let eyes = || friend[..half].iter().flatten().filter(|letter| **letter == b'k').count();
    if eyes() <= 6 {
        friend[..half].iter_mut().flatten().filter(|letter| **letter == b'k').for_each(|letter| *letter = b'8');
    }
}

/// What stands in the globe of the weather, on this row.
pub fn in_globe(view: &mut Canvas, design: &Design, bottom: i32) {
    let land = design.low_land(view, (12, 51), bottom, LOW);
    design.ink(view, 0, bottom + 1, b'3', WIDE, 12);
    let (tall, friend) = (design.art(Part::Tall, 12, 14), design.art(Part::Friend, 11, 10));
    design.plant(view, &land, &tall, 28 - width_of(&tall), 1.0);
    design.plant(view, &land, &friend, 32, 1.0);
}

/// The globe stands on the land of its scene.
pub fn under_globe(on: &mut Canvas, design: &Design) {
    design.ink(on, 18, 38, b'3', 27, 2);
    design.ink(on, 16, 40, b'2', 31, 3);
    design.ink(on, 16, 40, b'1', 31, 1);
    design.ink(on, 28, 41, b'y', 7, 1);
}

/// The small thing is larger the longer the row of days.
pub fn habit(on: &mut Canvas, design: &Design, streaks: &[i32]) {
    let land = design.low_land(on, (0, WIDE), 13, 0.4);
    for (i, streak) in (0..).zip(streaks) {
        let middle = 5 + i * 9;
        if *streak == 0 {
            on.fill_color(middle - 1, land.at(middle) - 1, FAINT, 2, 1);
        } else {
            let art = design.art(Part::Small, 7, 2 + (*streak).min(HABIT_DAYS));
            design.plant(on, &land, &art, middle - width_of(&art) / 2, 1.0);
        }
    }
}

/// Days that are over turn into footprints.
pub fn calendar(on: &mut Canvas, design: &Design, over: std::ops::Range<i32>, today: Option<i32>, marked: Option<i32>) {
    let corner = |cell: i32| (cell % 7 * DAY, cell / 7 * DAY);
    for cell in over {
        let (x, y) = corner(cell);
        for (i, (dx, dy)) in [(1, 7), (3, 6), (5, 7), (7, 6)].into_iter().enumerate() {
            design.ink(on, x + dx, y + dy, b"12"[i % 2], 1, 2);
        }
    }
    if let Some(cell) = today {
        let (x, y) = corner(cell);
        design.ink(on, x, y + 8, b'y', DAY, 1);
        let friend = design.art(Part::Friend, 8, 8);
        stamp(on, design, &friend, x + (DAY - width_of(&friend)) / 2, y + 7, 1.0);
    }
    if let Some(cell) = marked {
        let (x, y) = corner(cell);
        design.ink(on, x + 3, y + 7, b'f', 3, 2);
    }
}

/// What lies on the top of the wooden sign.
pub fn on_note(on: &mut Canvas, design: &Design) {
    let land = design.low_land(on, (0, WIDE), 7, 0.4);
    let small = design.art(Part::Small, 5, 5);
    design.plant(on, &land, &small, 44, 1.0);
}

/// Sparks over the tall thing while the processor works, and more small things the more memory is in use.
pub fn this_pc(on: &mut Canvas, design: &Design, look: &Look, load: Load) {
    let land = design.low_land(on, (0, WIDE), 33, LOW);
    let (tall, friend) = (design.art(Part::Tall, 16, FULL), design.art(Part::Friend, 10, 9));
    let small = design.art(Part::Small, 6, 8);
    let top = land.at(14) - tall.len() as i32;
    for i in 0..round(load.processor * 14.0) {
        let up = (look.tick() as f64 * 0.6 + i as f64 * 3.1) % 14.0;
        let x = 13.0 + (up / 3.0 + i as f64).sin() * (2.0 + up / 3.0);
        design.ink(on, x, top as f64 - up, if i % 3 == 0 { b'w' } else { b'y' }, 1, 1);
    }
    design.plant(on, &land, &tall, 13 - width_of(&tall) / 2, 1.0);
    design.plant(on, &land, &friend, 23, 1.0);
    for i in 0..round(load.memory * 4.0) {
        design.plant(on, &land, &small, 35 + i * 7, 1.0);
    }
}

/// The friend walks to the tall thing.
pub fn countdown(on: &mut Canvas, design: &Design, look: &Look, way: f64) {
    let land = design.low_land(on, (0, WIDE), 25, LOW);
    let (tall, friend) = (design.art(Part::Tall, 16, FULL), design.art(Part::Friend, 13, 13));
    let goal = WIDE - width_of(&tall) - 1;
    design.plant(on, &land, &tall, goal, 1.0);
    let way = way.clamp(0.0, 1.0);
    let x = 1 + round(way * (goal - width_of(&friend) - 2).max(0) as f64);
    for x in (2..x).step_by(3) {
        design.ink(on, x, land.at(x), b'3', 2, 1);
    }
    let steps = way < 1.0 && look.tick() % 16 < 8;
    stamp(on, design, &friend, x, land.at(x + width_of(&friend) / 2) - steps as i32, 1.0);
}

/// The tall thing shines, and goes out from the top with what is left, from 0 to 1.
pub fn usage(on: &mut Canvas, design: &Design, look: &Look, left: f64) {
    let land = design.low_land(on, (0, WIDE), 33, LOW);
    let left = left.clamp(0.0, 1.0);
    let (tall, friend) = (design.art(Part::Tall, 16, FULL), design.art(Part::Friend, 14, 13));
    let (wide, high) = (width_of(&tall), tall.len() as i32);
    let (x, bottom) = (32 - wide / 2, land.at(32) - 1);
    if left > 0.05 {
        let light = design.color(b'y') & 0xFF_FFFF | 0x22 << 24;
        for radius in [15, 10] {
            for dy in -radius..=radius {
                let half = ((radius * radius - dy * dy) as f64).sqrt();
                let y = bottom - high / 2 + dy;
                if y < bottom {
                    on.blend(32.0 - half, y, light, round(half * 2.0), 1);
                }
            }
        }
    }
    let lit = round(high as f64 * left);
    let (dark, bright) = tall.split_at((high - lit) as usize);
    stamp_faint(on, &dark.to_vec(), x, bottom - lit);
    stamp(on, design, &bright.to_vec(), x, bottom, 1.0);
    for i in 0..round(left * 9.0) {
        let up = (look.tick() / 2 + i * 5) % 16;
        design.ink(on, x - 2 + noise(i, 4) % (wide + 4), bottom - high / 2 - up, b'y', 1, 1);
    }
    design.plant(on, &land, &friend, 5, 1.0);
    let small = design.art(Part::Small, 7, 9);
    design.plant(on, &land, &small, WIDE - width_of(&small) - 4, 1.0);
}
