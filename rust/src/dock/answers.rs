//! What the dock tells the tests that watch it.
use super::*;

impl Dock {
    pub(super) fn answer_test(&mut self, w: usize, l: isize) -> Option<isize> {
        match w {
            Test::SWITCH_STEP => {
                self.switch_step(l).ok()?;
                return Some(0);
            }
            Test::SWITCH_FINISH => {
                self.switch_finish(l != 0).ok()?;
                return Some(0);
            }
            Test::BE_BUSY => {
                let (start, mut message) = (Instant::now(), MSG::default());
                while start.elapsed() < Duration::from_millis(l as u64) {
                    while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.into() {
                        unsafe { DispatchMessageW(&message) };
                    }
                    thread::sleep(Duration::from_millis(1));
                }
                return Some(0);
            }
            Test::SWITCHER => {
                return Some(
                    self.switcher.is_shown() as isize
                        | (self.switcher.is_moving() as isize) << 1
                        | (self.switcher.chosen() as isize) << 8,
                )
            }
            _ => (),
        }
        let count = self.view.layout.places.len();
        let pair = |x: i32, y: i32| (x as isize) << 32 | (y as u32) as isize;
        let test = self.test.as_mut()?;
        Some(match w {
            Test::SET_MOUSE => {
                test.mouse = ((l >> 32) as i32, l as i32);
                0
            }
            Test::SET_SITUATION => {
                test.situation = l as u32;
                0
            }
            Test::SET_SCALE => {
                test.screens[0].scale = l as f32 / 100.0;
                0
            }
            Test::SET_AREA | Test::ADD_SCREEN => {
                let side = |i: i32| (l >> (16 * i)) as i16 as i32;
                let area = (side(3), side(2), side(1), side(0));
                let new = Screen { whole: area, free: area, ..test.screens[0].clone() };
                if w == Test::SET_AREA {
                    test.screens = vec![new];
                } else {
                    test.screens.push(Screen { name: "other".into(), is_main: false, ..new });
                }
                0
            }
            Test::SET_MENU_CHOICE => {
                test.menu_choice = Some(l as usize);
                0
            }
            Test::OFFSET => self.view.root.Offset().map(|offset| pair(offset.X as i32, offset.Y as i32)).ok()?,
            Test::STATE => {
                let flags = [
                    self.is_away,
                    self.hiding.is_shown,
                    self.motion.is_moving(),
                    self.scenery_away,
                    self.scenery.is_calm,
                    self.is_dragging,
                ];
                let edge = [DockEdge::Bottom, DockEdge::Top, DockEdge::Left, DockEdge::Right]
                    .iter()
                    .position(|edge| *edge == self.settings.edge)?;
                flags.iter().enumerate().map(|(i, on)| (*on as isize) << i).sum::<isize>()
                    | (edge as isize) << 8
                    | (count as isize) << 16
            }
            Test::GROWTH => (self.scenery.growth() * 1000.0) as isize,
            Test::PANEL => {
                let (results, tiles) = self.panel.counts();
                self.panel.is_open as isize
                    | (self.panel.motion.is_moving() as isize) << 1
                    | (results as isize) << 8
                    | (tiles as isize) << 16
            }
            Test::BAR => self.bar_state(),
            Test::MAKER_PART.. => {
                let (x, y) = self.maker.spot(w - Test::MAKER_PART)?;
                pair(x, y)
            }
            Test::STATUS_PANEL_PART.. => {
                let (x, y) = self.status.panel.as_ref()?.middle_of(w - Test::STATUS_PANEL_PART)?;
                pair(x, y)
            }
            Test::BAR_PART.. => {
                let bar = self.status.bar.as_ref()?;
                let (x, y) = middle(bar.place_of(w - Test::BAR_PART)?);
                pair(x - bar.card.place.left, y - bar.card.place.top)
            }
            Test::CUSTOMIZE_PART.. => {
                let (x, y) = self.customize.spot(w - Test::CUSTOMIZE_PART)?;
                pair(x, y)
            }
            Test::SIGN_PART.. => {
                let (place, _) = self.switcher.sign_place(w - Test::SIGN_PART)?;
                pair((place.x + place.width / 2.0) as i32, (place.y + place.height / 2.0) as i32)
            }
            Test::PANEL_PART.. => {
                let ((x, y), panel) = (middle(self.panel.tile_place(w - Test::PANEL_PART)?), self.panel.place());
                pair(x - panel.left, y - panel.top)
            }
            Test::PART.. => {
                let (_, place) = self.view.layout.places.get(w - Test::PART)?;
                let middle = |at: f32, long: f32| ((at + long / 2.0) * self.scale) as i32;
                pair(middle(place.x, place.width), middle(place.y, place.height))
            }
            _ => return None,
        })
    }
}
