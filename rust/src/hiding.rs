//! Decides when the dock is needed: on the desktop, while nothing covers its place, or when the mouse asks for it at the
//! edge of the screen it is on. Asked ten times a second.
use crate::scene::DockEdge;
use windows::Win32::Foundation::RECT;

const TICKS_TO_SHOW_AT_BOTTOM: i32 = 1;
const TICKS_TO_SHOW_AT_OTHER_EDGES: i32 = 3;
const TICKS_UNNEEDED_TO_HIDE: i32 = 18;
const LONGER_TICKS: i32 = 12;
const TICKS_CALLED: i32 = 30;

/// What the dock found out just now.
#[derive(Clone, Copy)]
pub struct Situation {
    pub edge: DockEdge,
    pub place: RECT,
    pub screen: RECT,
    pub mouse: (i32, i32),
    /// Clicked, scrolled or typed since the last time.
    pub acted: bool,
    pub menu_open: bool,
    /// Some(true) if the window in front is an app, Some(false) if it is the desktop. Start, search and the dock itself
    /// can take focus without the person leaving the desktop, so for those it is None.
    pub app_in_front: Option<bool>,
    pub full_screen: bool,
    pub covered: bool,
}

pub struct Hiding {
    pub is_shown: bool,
    /// An app fills the screen, and the person has not gone back to the desktop in the meantime.
    pub in_full_screen: bool,
    ticks_at_edge: i32,
    ticks_unneeded: i32,
    ticks_to_ignore_use: i32,
    on_desktop: bool,
    sent_away: bool,
    ticks_called: i32,
}

impl Default for Hiding {
    fn default() -> Self {
        Hiding {
            is_shown: true,
            in_full_screen: false,
            ticks_at_edge: 0,
            ticks_unneeded: 0,
            ticks_to_ignore_use: 0,
            on_desktop: false,
            sent_away: false,
            ticks_called: 0,
        }
    }
}

impl Hiding {
    /// Stays about a second longer than usual, unless the app behind is used.
    pub fn linger_longer(&mut self) {
        self.ticks_unneeded = -LONGER_TICKS;
    }

    /// Comes up for three seconds wherever the person is, because they opened Dockcraft again.
    pub fn call(&mut self) {
        (self.ticks_called, self.sent_away) = (TICKS_CALLED, false);
    }

    /// Returns whether the dock should now show or hide, if that changes.
    pub fn update(&mut self, now: &Situation) -> Option<bool> {
        self.ticks_at_edge = if is_at_edge(now) { self.ticks_at_edge + 1 } else { 0 };
        if self.ticks_at_edge == 0 {
            self.sent_away = false;
        }
        let mouse_on_dock = self.is_shown && is_on_dock(now);
        if let Some(app) = now.app_in_front {
            self.on_desktop = !app;
        }
        let full_screen = now.full_screen && !self.on_desktop;
        self.in_full_screen = full_screen;
        let in_use = mouse_on_dock || now.menu_open;
        // A click on the dock or its menu can end just after the mouse left it or the menu closed.
        self.ticks_to_ignore_use =
            if now.menu_open { 3 } else { (mouse_on_dock as i32).max(self.ticks_to_ignore_use - 1) };
        let free = self.on_desktop || (!full_screen && !now.covered);
        // Using the app behind the dock sends it away, until the mouse comes back to the edge.
        let called = self.ticks_called > 0;
        self.ticks_called -= called as i32;
        let send_away = self.is_shown
            && !called
            && !free
            && now.acted
            && !in_use
            && self.ticks_to_ignore_use == 0
            && now.app_in_front == Some(true);
        self.sent_away |= send_away;

        let ticks_to_show =
            if now.edge == DockEdge::Bottom { TICKS_TO_SHOW_AT_BOTTOM } else { TICKS_TO_SHOW_AT_OTHER_EDGES };
        let needed =
            called || free || (!full_screen && (in_use || (self.ticks_at_edge >= ticks_to_show && !self.sent_away)));
        self.ticks_unneeded = if needed { 0 } else { self.ticks_unneeded + 1 };
        let show =
            needed || (self.is_shown && !full_screen && !send_away && self.ticks_unneeded < TICKS_UNNEEDED_TO_HIDE);
        (show != std::mem::replace(&mut self.is_shown, show)).then_some(show)
    }
}

/// Apps have tabs, menus and scroll bars at the other edges, so there it takes a short wait right where the dock is.
fn is_at_edge(now: &Situation) -> bool {
    let ((x, y), place, screen) = (now.mouse, now.place, now.screen);
    if !is_on_screen(now) {
        return false;
    }
    let along = x >= place.left && x < place.right;
    let beside = y >= place.top && y < place.bottom;
    match now.edge {
        DockEdge::Top => y <= screen.top && along,
        DockEdge::Left => x <= screen.left && beside,
        DockEdge::Right => x >= screen.right - 1 && beside,
        DockEdge::Bottom => y >= screen.bottom - 1,
    }
}

/// Another screen can lie beyond the edge.
fn is_on_screen(now: &Situation) -> bool {
    let ((x, y), screen) = (now.mouse, now.screen);
    (screen.left..screen.right).contains(&x) && (screen.top..screen.bottom).contains(&y)
}

/// Includes the gap between the dock and the edge.
fn is_on_dock(now: &Situation) -> bool {
    let ((x, y), place, edge) = (now.mouse, now.place, now.edge);
    is_on_screen(now)
        && (x >= place.left || edge == DockEdge::Left)
        && (x < place.right || edge == DockEdge::Right)
        && (y >= place.top || edge == DockEdge::Top)
        && (y < place.bottom || edge == DockEdge::Bottom)
}

#[cfg(test)]
mod tests {
    use super::*;

    const OVER_APP: Situation = Situation {
        edge: DockEdge::Bottom,
        place: RECT { left: 500, top: 1148, right: 1400, bottom: 1192 },
        screen: RECT { left: 0, top: 0, right: 1920, bottom: 1200 },
        mouse: (900, 500),
        acted: false,
        menu_open: false,
        app_in_front: Some(true),
        full_screen: false,
        covered: true,
    };
    const AT_EDGE: Situation = Situation { mouse: (100, 1199), ..OVER_APP };

    fn ticks_until_change(hiding: &mut Hiding, now: Situation) -> Option<(i32, bool)> {
        (1..100).find_map(|tick| hiding.update(&now).map(|show| (tick, show)))
    }

    #[test]
    fn stays_on_the_desktop_and_hides_over_an_app_after_a_while() {
        let mut hiding = Hiding::default();
        let desktop = Situation { app_in_front: Some(false), ..OVER_APP };
        assert_eq!(ticks_until_change(&mut hiding, desktop), None);
        assert_eq!(ticks_until_change(&mut hiding, OVER_APP), Some((18, false)));
        assert_eq!(ticks_until_change(&mut hiding, AT_EDGE), Some((1, true)));
    }

    #[test]
    fn using_the_app_sends_it_away_until_the_mouse_comes_back() {
        let mut hiding = Hiding::default();
        hiding.update(&AT_EDGE);
        let typing = Situation { acted: true, ..OVER_APP };
        assert_eq!(ticks_until_change(&mut hiding, typing), Some((1, false)));
        hiding.update(&OVER_APP); // The mouse is on its way.
        assert_eq!(ticks_until_change(&mut hiding, AT_EDGE), Some((1, true)));
    }

    #[test]
    fn stays_away_in_full_screen_and_waits_at_the_side() {
        let mut hiding = Hiding::default();
        let full = Situation { full_screen: true, ..OVER_APP };
        assert_eq!(hiding.update(&full), Some(false));
        assert_eq!(ticks_until_change(&mut hiding, Situation { full_screen: true, ..AT_EDGE }), None);
        let side = Situation {
            edge: DockEdge::Left,
            place: RECT { left: 8, top: 300, right: 52, bottom: 900 },
            mouse: (0, 500),
            ..OVER_APP
        };
        assert_eq!(ticks_until_change(&mut hiding, Situation { mouse: (0, 100), ..side }), None);
        assert_eq!(ticks_until_change(&mut hiding, side), Some((3, true)));
    }

    #[test]
    fn comes_when_it_is_called_even_in_full_screen() {
        let mut hiding = Hiding::default();
        let full = Situation { full_screen: true, acted: true, ..OVER_APP };
        assert_eq!(hiding.update(&full), Some(false));
        hiding.call();
        assert_eq!(hiding.update(&full), Some(true));
        assert_eq!(ticks_until_change(&mut hiding, full), Some((TICKS_CALLED, false)));
    }

    #[test]
    fn ignores_the_mouse_on_a_screen_below_or_beside_it() {
        let mut hiding = Hiding::default();
        assert_eq!(ticks_until_change(&mut hiding, OVER_APP), Some((18, false)));
        for mouse in [(100, 1300), (-300, 1199), (2500, 1199)] {
            assert_eq!(ticks_until_change(&mut hiding, Situation { mouse, ..OVER_APP }), None);
        }
    }

    #[test]
    fn stays_while_a_menu_is_open_or_the_mouse_is_on_it() {
        let mut hiding = Hiding::default();
        assert_eq!(ticks_until_change(&mut hiding, Situation { menu_open: true, acted: true, ..OVER_APP }), None);
        assert_eq!(ticks_until_change(&mut hiding, Situation { mouse: (900, 1195), acted: true, ..OVER_APP }), None);
    }
}
