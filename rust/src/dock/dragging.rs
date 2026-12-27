//! Pressing, dragging and letting go of the dock, which can move it to another edge or another screen.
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
            self.dragged_over = self.screen;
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
        let other = self.other_screen_at(mouse);
        let (screen, scale) = other.as_ref().map_or((self.screen, self.scale), |other| (other.whole, other.scale));
        if screen != std::mem::replace(&mut self.dragged_over, screen) {
            self.reachable.clear(); // The sides of another screen have not been left yet.
        }
        let (sides, zone) = (sides_from(screen, mouse), SIDE_ZONE * scale as f64);
        for (edge, distance) in sides {
            if distance as f64 > zone && !self.reachable.contains(&edge) {
                self.reachable.push(edge); // Only coming near a side counts, not still being there.
            }
        }
        let near = sides.into_iter().filter(|(edge, distance)| {
            let is_new = other.is_some() || *edge != self.settings.edge;
            *distance as f64 <= zone && is_new && self.reachable.contains(edge)
        });
        let Some((edge, _)) = near.min_by_key(|(_, distance)| *distance) else { return Ok(()) };
        self.reachable.retain(|e| other.is_none() && *e != self.settings.edge);
        match other {
            Some(other) => self.move_to_screen(&other, edge)?,
            None => self.move_to_edge(edge)?,
        }
        self.hold_from(mouse);
        Ok(())
    }

    fn other_screen_at(&self, mouse: (i32, i32)) -> Option<Screen> {
        self.screens().into_iter().find(|one| one.whole != self.screen && screens::contains(one.whole, mouse))
    }

    fn move_to_screen(&mut self, other: &Screen, edge: DockEdge) -> Result<()> {
        let from = middle(self.place());
        self.settings.screen = (!other.is_main).then(|| other.name.clone());
        self.use_screen(other)?;
        self.move_to_edge_from(edge, from)
    }

    pub(super) fn move_to_edge(&mut self, edge: DockEdge) -> Result<()> {
        self.move_to_edge_from(edge, middle(self.place()))
    }

    fn move_to_edge_from(&mut self, edge: DockEdge, from: (i32, i32)) -> Result<()> {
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
    pub(super) fn release(&mut self, x: i32, y: i32) -> Result<Option<Part>> {
        let Some(press) = self.pressed.take() else { return Ok(None) };
        let _ = self.view.hold(None); // If it fails, so does the next drawing, which is noticed.
        if self.test.is_none() {
            let _ = unsafe { ReleaseCapture() };
        }
        if self.is_dragging {
            // Let go in the middle of another screen, it goes to the nearest side there.
            let mouse = self.mouse();
            if let Some(other) = self.other_screen_at(mouse) {
                let sides = sides_from(other.whole, mouse);
                let nearest = sides.into_iter().min_by_key(|(_, distance)| *distance);
                self.move_to_screen(&other, nearest.map_or(self.settings.edge, |(edge, _)| edge))?;
            }
            self.end_drag();
            return Ok(None);
        }
        Ok(press.part.filter(|part| self.view.part_at(x as f32, y as f32) == Some(*part)))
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

/// How far this place is from each side of a screen.
fn sides_from((left, top, right, bottom): Area, (x, y): (i32, i32)) -> [(DockEdge, i32); 4] {
    [
        (DockEdge::Bottom, bottom - 1 - y),
        (DockEdge::Top, y - top),
        (DockEdge::Left, x - left),
        (DockEdge::Right, right - 1 - x),
    ]
}
