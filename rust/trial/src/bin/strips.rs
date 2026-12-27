//! Draws the strips between the sections of the README, with the dock's own scenery: strips <folder>
use dockcraft::canvas::noise;
use dockcraft::design::{Design, Theme};
use dockcraft::scene::{DockEdge, Scene, SceneKind};
use dockcraft::starters::STARTERS;
use std::fmt::Write;
use std::sync::Arc;

const WIDE: i32 = 240;
const SKY: i32 = 40; // Above the ground's lower edge.
const GLASS: i32 = 5; // What shows of the dock.
const BEYOND: i32 = 3; // The dock goes on past both ends.

/// How the small pixels in the air move, as the end of a CSS animation and its seconds.
struct Air {
    dot: &'static str,
    moves: &'static str,
    seconds: i32,
}

const SNOW: Air =
    Air { dot: "#fff", moves: "from{transform:translate(0,-50px)}to{transform:translate(6px,46px)}", seconds: 14 };
const PETALS: Air = Air {
    dot: "#ffb7d0",
    moves: "from{transform:translate(24px,-50px)}to{transform:translate(-24px,46px)}",
    seconds: 18,
};
const FIREFLIES: Air = Air {
    dot: "#f2c744",
    moves: "0%,100%{opacity:0;transform:translate(0,0)}50%{opacity:1;transform:translate(5px,-3px)}",
    seconds: 6,
};
const BUBBLES: Air =
    Air { dot: "#cfe8ff", moves: "from{transform:translate(0,46px)}to{transform:translate(3px,-50px)}", seconds: 12 };
const STARS: Air = Air { dot: "#fff", moves: "0%,100%{opacity:.25}50%{opacity:1}", seconds: 5 };

fn main() {
    let folder = std::env::args().nth(1).expect("usage: strips <folder>");
    let own = |name: &str| {
        let starter = STARTERS.iter().find(|one| one.name == name).expect("a scene of that name");
        Theme::Own(Arc::new(Design::from(starter)))
    };
    let all: [(&str, Theme, [&str; 4], Air); 6] = [
        ("snow", SceneKind::Snow.into(), ["#262b63", "#2f3f80", "#3f5a9f", "#5577bd"], SNOW),
        ("grass", SceneKind::Grass.into(), ["#1c4a41", "#28604a", "#387a55", "#4c9463"], FIREFLIES),
        ("cherry", SceneKind::CherryBlossom.into(), ["#4e2a58", "#73395f", "#98506f", "#b96a83"], PETALS),
        ("reef", own("Coral reef"), ["#17305f", "#1d4377", "#25588f", "#2f6fa6"], BUBBLES),
        ("desert", own("Desert night"), ["#2a2350", "#46305f", "#6d4168", "#96566a"], STARS),
        ("moon", own("Moon base"), ["#0c0e22", "#12152f", "#191d3d", "#22284d"], STARS),
    ];
    for (name, theme, sky, air) in all {
        let picture = strip(theme, sky, air);
        std::fs::write(format!("{folder}/strip-{name}.svg"), picture).expect("the folder has to exist");
    }
}

fn strip(theme: Theme, sky: [&str; 4], air: Air) -> String {
    let mut scene = Scene::new(theme, DockEdge::Bottom, WIDE + 2 * BEYOND, 44);
    let (left, top, wide) = (scene.dock_x + BEYOND, scene.dock_y - SKY, scene.width());
    let high = SKY + GLASS;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {WIDE} {high}\" shape-rendering=\"crispEdges\">\n<style>\
         .a{{fill:{};animation:a {}s linear infinite}}@keyframes a{{{}}}\
         @media(prefers-reduced-motion:reduce){{.a{{animation:none}}}}</style>\n",
        air.dot, air.seconds, air.moves
    );
    for (i, color) in sky.iter().enumerate() {
        let _ = writeln!(svg, "<path fill=\"{color}\" d=\"M0 {}h{WIDE}v{high}H0z\"/>", i as i32 * 10);
    }
    for i in 0..26 {
        let (x, y) = (noise(i, 1).rem_euclid(WIDE), noise(i, 2).rem_euclid(26) + 1);
        let late = i * 53 % 26 * air.seconds * 10 / 26;
        let _ = writeln!(
            svg,
            "<path class=\"a\" style=\"animation-delay:-{}.{}s\" d=\"M{x} {y}h1v1h-1z\"/>",
            late / 10,
            late % 10
        );
    }
    let _ = writeln!(svg, "<path fill=\"#23262e\" d=\"M0 {SKY}h{WIDE}v{GLASS}H0z\"/>");
    let pixels = scene.still(1.0);
    // Neighbors of one color are one piece, and all pieces of a color one path.
    let mut paths: Vec<(u32, String)> = vec![];
    for y in 0..high {
        let mut x = 0;
        while x < WIDE {
            let at = |x: i32| pixels.get(((top + y) * wide + left + x) as usize).copied().unwrap_or(0);
            let (from, color) = (x, at(x));
            while x < WIDE && at(x) == color {
                x += 1;
            }
            if color >> 24 != 0 {
                let i = paths.iter().position(|(known, _)| *known == color).unwrap_or_else(|| {
                    paths.push((color, String::new()));
                    paths.len() - 1
                });
                let _ = write!(paths[i].1, "M{from} {y}h{}v1H{from}z", x - from);
            }
        }
    }
    for (color, path) in paths {
        let _ = writeln!(svg, "<path fill=\"#{:06x}\" d=\"{path}\"/>", color & 0xFFFFFF);
    }
    svg + "</svg>\n"
}
