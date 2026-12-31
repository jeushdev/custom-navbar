//! How the dock looks and what is on it, as the person chose it in the Customize window. Everything starts out as the
//! dock's original look.
use crate::design::Theme;
use crate::graphics::Style;
use crate::layout::is_upright;
use crate::scene::{DockEdge, SceneKind};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Along {
    Start,
    #[default]
    Middle,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Size {
    Small,
    #[default]
    Normal,
    Large,
    ExtraLarge,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Corners {
    #[default]
    Round,
    Soft,
    Square,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tint {
    #[default]
    Charcoal,
    Night,
    Forest,
    Plum,
    Cocoa,
    Black,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Glass {
    Clear,
    #[default]
    Frosted,
    Solid,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Accent {
    #[default]
    Grass,
    Sky,
    Blossom,
    Sun,
    Fox,
}

/// Something on the dock that can be left out.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Piece {
    Search,
    Music,
    Usage,
    Tray,
    Status,
    Clock,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Look {
    pub along: Along,
    pub size: Size,
    pub corners: Corners,
    pub tint: Tint,
    pub glass: Glass,
    pub accent: Accent,
    pub no_scenery: bool,
    pub hidden: Vec<Piece>,
}

/// One choice in the Customize window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Edge(DockEdge),
    Along(Along),
    Size(Size),
    Corners(Corners),
    Tint(Tint),
    Glass(Glass),
    Accent(Accent),
    /// None for a dock without any.
    Scenery(Option<SceneKind>),
    Show(Piece, bool),
    /// Back to the original look. Pinned apps and keys stay as they are.
    Original,
}

impl Along {
    pub const ALL: [Along; 3] = [Along::Start, Along::Middle, Along::End];

    pub fn name(self, edge: DockEdge) -> &'static str {
        match (self, is_upright(edge)) {
            (Along::Start, false) => "Left",
            (Along::Start, true) => "Top",
            (Along::Middle, _) => "Middle",
            (Along::End, false) => "Right",
            (Along::End, true) => "Bottom",
        }
    }
}

impl Size {
    pub const ALL: [Size; 4] = [Size::Small, Size::Normal, Size::Large, Size::ExtraLarge];

    pub fn name(self) -> &'static str {
        ["Small", "Normal", "Large", "Extra large"][self as usize]
    }

    pub fn times(self) -> f32 {
        match self {
            Size::Small => 0.85,
            Size::Normal => 1.0,
            Size::Large => 1.2,
            Size::ExtraLarge => 1.45,
        }
    }
}

impl Corners {
    pub const ALL: [Corners; 3] = [Corners::Round, Corners::Soft, Corners::Square];

    pub fn radius(self) -> f32 {
        match self {
            Corners::Round => 14.0,
            Corners::Soft => 8.0,
            Corners::Square => 2.0,
        }
    }
}

impl Tint {
    pub const ALL: [Tint; 6] = [Tint::Charcoal, Tint::Night, Tint::Forest, Tint::Plum, Tint::Cocoa, Tint::Black];

    /// Dark enough for the light text on it.
    pub fn rgb(self) -> u32 {
        match self {
            Tint::Charcoal => 0x262624,
            Tint::Night => 0x1B2A4A,
            Tint::Forest => 0x1C3A2B,
            Tint::Plum => 0x3D2145,
            Tint::Cocoa => 0x452A1D,
            Tint::Black => 0x050507,
        }
    }
}

impl Glass {
    pub const ALL: [Glass; 3] = [Glass::Clear, Glass::Frosted, Glass::Solid];

    fn alpha(self) -> u32 {
        match self {
            Glass::Clear => 0x80,
            Glass::Frosted => 0xAD,
            Glass::Solid => 0xF5,
        }
    }
}

impl Accent {
    pub const ALL: [Accent; 5] = [Accent::Grass, Accent::Sky, Accent::Blossom, Accent::Sun, Accent::Fox];

    /// From the colors of the scenery.
    pub fn argb(self) -> u32 {
        match self {
            Accent::Grass => 0xFF6CC24A,
            Accent::Sky => 0xFF5AB0EE,
            Accent::Blossom => 0xFFE58BAE,
            Accent::Sun => 0xFFF4C542,
            Accent::Fox => 0xFFE8804A,
        }
    }
}

impl Look {
    pub fn shows(&self, piece: Piece) -> bool {
        !self.hidden.contains(&piece)
    }

    pub fn style(&self) -> Style {
        Style {
            tint: self.glass.alpha() << 24 | self.tint.rgb(),
            radius: self.corners.radius(),
            accent: self.accent.argb(),
        }
    }

    /// As it is with a scene that somebody made, which brings its own glass.
    pub fn in_theme(&self, theme: &Theme) -> Look {
        Look { tint: theme.own().map_or(self.tint, |design| design.glass), ..self.clone() }
    }

    /// Changes what is part of the look. Returns false for what is kept elsewhere.
    pub fn change(&mut self, change: Change) -> bool {
        match change {
            Change::Along(along) => self.along = along,
            Change::Size(size) => self.size = size,
            Change::Corners(corners) => self.corners = corners,
            Change::Tint(tint) => self.tint = tint,
            Change::Glass(glass) => self.glass = glass,
            Change::Accent(accent) => self.accent = accent,
            Change::Scenery(kind) => {
                self.no_scenery = kind.is_none();
                return kind.is_none();
            }
            Change::Show(piece, shows) => {
                self.hidden.retain(|hidden| *hidden != piece);
                if !shows {
                    self.hidden.push(piece);
                }
            }
            Change::Original => {
                *self = Look::default();
                return false;
            }
            Change::Edge(_) => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_out_as_the_original() {
        let style = Look::default().style();
        assert_eq!((style.tint, style.radius, style.accent), (0xAD262624, 14.0, 0xFF6CC24A));
    }

    #[test]
    fn hides_and_shows_pieces() {
        let mut look = Look::default();
        for _ in 0..2 {
            assert!(look.change(Change::Show(Piece::Usage, false)));
        }
        assert_eq!((look.hidden.len(), look.shows(Piece::Usage), look.shows(Piece::Clock)), (1, false, true));
        look.change(Change::Show(Piece::Usage, true));
        assert_eq!(look, Look::default());
    }
}
