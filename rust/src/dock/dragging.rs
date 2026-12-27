//! Pressing, dragging and letting go of the dock, which can move it to another edge of the screen.
use super::*;

impl Dock {
    pub(super) fn press(&mut self, x: i32, y: i32) -> Result<()> {
        let part = self.view.part_at(x as f32, y as f32);
        self.view.hold(part)?;
        let on_button = part.is_some_and(|part| !matches!(part, Part::Music | Part::Usage));
        self.tip.hide();
        let _ = unsafe { KillTimer(self.input, TIP_TIMER) };
        self.pressed =
            Some(Press { at: self.mouse(), part, distance: if on_button { DRAG_FROM_BUTTON } else { DRAG_FROM } });
        if self.test.is_none() {
            unsafe { SetCapture(self.input) }; // Else a fast mouse would leave the dock unnoticed.
        }
        Ok(())
    }

    pub(super) fn mouse_moved(&mut self, x: i32, y: i32) -> Result<()> {
        let mouse = self.mouse();
        if !self.is_dragging {
            let Some(press) = &self.pressed else {
                self.watch_for_leaving(self.input);
                let part = self.view.part_at(x as f32, y as f32);
                return self.hover(part.map(Hovered::Part));
            };
            if distance(mouse, press.at) < press.distance * self.scale as f64 {
                return Ok(());
            }
            self.is_dragging = true;
            self.reachable.clear();
            self.hover(None)?;
            self.tray_list.hide();
            self.dismiss_panel(true);
            self.scenery.set_moving(false);
            self.hold_from(mouse);
        }
        self.change_edge_near(mouse)
    }

    pub(super) fn watch_for_leaving(&self, window: HWND) {
        if self.test.is_none() {
            let mut event = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: window,
                dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut event) };
        }
    }

    fn hold_from(&mut self, mouse: (i32, i32)) {
        self.motion.hold((mouse.0 as f64, mouse.1 as f64));
        self.keep_moving();
    }

    fn change_edge_near(&mut self, mouse: (i32, i32)) -> Result<()> {
        let (screen, zone) = (self.screen, SIDE_ZONE * self.scale as f64);
        let sides = [
            (DockEdge::Bottom, screen.3 - 1 - mouse.1),
            (DockEdge::Top, mouse.1 - screen.1),
            (DockEdge::Left, mouse.0 - screen.0),
            (DockEdge::Right, screen.2 - 1 - mouse.0),
        ];
        for (edge, distance) in sides {
            if distance as f64 > zone && !self.reachable.contains(&edge) {
                self.reachable.push(edge); // Only coming near a side counts, not still being there.
            }
        }
        let near = sides.into_iter().filter(|(edge, distance)| {
            *distance as f64 <= zone && *edge != self.settings.edge && self.reachable.contains(edge)
        });
        let Some((edge, _)) = near.min_by_key(|(_, distance)| *distance) else { return Ok(()) };
        self.reachable.retain(|e| *e != self.settings.edge);
        self.move_to_edge(edge)?;
        self.hold_from(mouse);
        Ok(())
    }

    pub(super) fn move_to_edge(&mut self, edge: DockEdge) -> Result<()> {
        let from = middle(self.place());
        self.settings.edge = edge;
        self.save();
        self.scenery_away = true; // It grows back when the dock has settled in its new place.
        self.scenery.visual.SetIsVisible(false)?;
        self.scenery.grow_from(0.0)?;
        self.facts = self.latest.for_dock(self.settings.show_status_bar, clock(is_upright(edge)));
        self.arrange_bar()?; // It may have to leave the top to the dock.
        self.draw_dock()?;
        self.put_in_place(Some(from))
    }

    /// Returns what was clicked, if it wasn't dragged.
    pub(super) fn release(&mut self, x: i32, y: i32) -> Option<Part> {
        let press = self.pressed.take()?;
        let _ = self.view.hold(None); // If it fails, so does the next drawing, which is noticed.
        if self.test.is_none() {
            let _ = unsafe { ReleaseCapture() };
        }
        if self.is_dragging {
            self.end_drag();
            return None;
        }
        press.part.filter(|part| self.view.part_at(x as f32, y as f32) == Some(*part))
    }

    pub(super) fn end_drag(&mut self) {
        self.pressed = None;
        let _ = self.view.hold(None);
        if std::mem::take(&mut self.is_dragging) {
            self.motion.let_go();
            self.keep_moving();
        }
    }
}
