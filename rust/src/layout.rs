//! Where everything on the dock goes: in a row, or below each other on an upright dock. Sizes are in units that are one
//! pixel large on a screen without scaling.
use crate::graphics::Place;
use crate::look::Along;
use crate::scene::DockEdge;

pub const THICKNESS: f32 = 44.0;
pub const GAP_TO_EDGE: f32 = 8.0;
pub const BORDER: f32 = 1.5;
/// Room for one app.
pub const CELL: (f32, f32) = (36.0, 38.0);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Start,
    Search,
    App(usize),
    Line,
    Music,
    Previous,
    PlayPause,
    Next,
    Usage,
    Tray,
    Status,
    Clock,
}

/// A part with its size, and the free space before and after it.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub part: Part,
    pub width: f32,
    pub height: f32,
    pub before: f32,
    pub after: f32,
}

impl Item {
    pub fn new(part: Part, width: f32, height: f32) -> Self {
        Item { part, width, height, before: 0.0, after: 0.0 }
    }

    pub fn spaced(self, before: f32, after: f32) -> Self {
        Item { before, after, ..self }
    }
}

pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub places: Vec<(Part, Place)>,
}

pub fn is_upright(edge: DockEdge) -> bool {
    matches!(edge, DockEdge::Left | DockEdge::Right)
}

/// Puts the parts one after another, each in the middle of the dock's thickness.
pub fn arrange(upright: bool, items: &[Item]) -> Layout {
    let padding = BORDER + if upright { 6.0 } else { 8.0 };
    let mut at = padding;
    let mut places = vec![];
    for item in items {
        at += item.before;
        let place = if upright {
            Place { x: (THICKNESS - item.width) / 2.0, y: at, width: item.width, height: item.height }
        } else {
            // Everything sits a little lower, away from the snow.
            Place { x: at, y: (THICKNESS + 2.0 - item.height) / 2.0, width: item.width, height: item.height }
        };
        places.push((item.part, place));
        at += item.after + if upright { item.height } else { item.width };
    }
    let length = (at + padding).ceil();
    if upright {
        Layout { width: THICKNESS, height: length, places }
    } else {
        Layout { width: length, height: THICKNESS, places }
    }
}

/// The top left corner of a dock of this size, in pixels, somewhere along its edge of the area.
pub fn corner(
    edge: DockEdge,
    along: Along,
    (left, top, right, bottom): (i32, i32, i32, i32),
    (width, height): (i32, i32),
    gap: i32,
) -> (i32, i32) {
    let place = |from: i32, to: i32, long: i32| match along {
        Along::Start => from + gap,
        Along::Middle => from + (to - from - long) / 2,
        Along::End => to - gap - long,
    };
    let (x, y) = (place(left, right, width), place(top, bottom, height));
    match edge {
        DockEdge::Bottom => (x, bottom - gap - height),
        DockEdge::Top => (x, top + gap),
        DockEdge::Left => (left + gap, y),
        DockEdge::Right => (right - gap - width, y),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEMS: [Item; 2] = [
        Item { part: Part::Start, width: 36.0, height: 38.0, before: 0.0, after: 0.0 },
        Item { part: Part::Line, width: 1.5, height: 22.0, before: 8.0, after: 8.0 },
    ];

    #[test]
    fn goes_along_the_dock() {
        let row = arrange(false, &ITEMS);
        assert_eq!((row.width, row.height), (73.0, 44.0));
        assert_eq!(row.places[1], (Part::Line, Place { x: 53.5, y: 12.0, width: 1.5, height: 22.0 }));
        let column = arrange(true, &ITEMS);
        assert_eq!((column.width, column.height), (44.0, 91.0));
        assert_eq!(column.places[0].1, Place { x: 4.0, y: 7.5, width: 36.0, height: 38.0 });
    }

    #[test]
    fn stays_in_the_middle_of_each_edge() {
        let place = |edge| corner(edge, Along::Middle, (100, 0, 1100, 600), (400, 44), 8);
        assert_eq!([DockEdge::Bottom, DockEdge::Top].map(place), [(400, 548), (400, 8)]);
        let place = |edge| corner(edge, Along::Middle, (100, 0, 1100, 600), (44, 400), 8);
        assert_eq!([DockEdge::Left, DockEdge::Right].map(place), [(108, 100), (1048, 100)]);
    }

    #[test]
    fn goes_to_the_corners() {
        let place = |edge, along, size| corner(edge, along, (100, 0, 1100, 600), size, 8);
        assert_eq!(place(DockEdge::Bottom, Along::Start, (400, 44)), (108, 548));
        assert_eq!(place(DockEdge::Top, Along::End, (400, 44)), (692, 8));
        assert_eq!(place(DockEdge::Right, Along::End, (44, 400)), (1048, 192));
    }
}
