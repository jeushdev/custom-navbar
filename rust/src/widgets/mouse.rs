//! What the mouse does on the widgets: pressing, dragging, their buttons and their menus.
use super::*;

impl Widgets {
    pub(super) fn index(&self, window: HWND) -> Option<usize> {
        self.widgets.iter().position(|widget| widget.window == window)
    }

    pub(super) fn what_at(&self, i: usize, (x, y): (i32, i32)) -> Option<What> {
        self.card(i).at(x as f32 / self.unit, y as f32 / self.unit)
    }

    pub(super) fn press(&mut self, i: usize, (x, y): (i32, i32), again: bool) -> Result<()> {
        let widget = &self.widgets[i];
        let (kind, at) = (widget.kind, widget.at);
        let what = self.what_at(i, (x, y));
        let typed_here = |typing: &Typing| typing.kind == kind && what == Some(What::Type(typing.field));
        if self.typing.as_ref().is_some_and(typed_here) {
            return self.place_caret(i, (x, y), again);
        }
        self.finish_typing(true)?;
        unsafe { SetCapture(self.widgets[i].window) };
        self.held = Some(Held { kind, from: (at.0 + x, at.1 + y), at, what, drags: false });
        self.refresh(false)
    }

    pub(super) fn mouse_moved(&mut self, i: usize, (x, y): (i32, i32), pressed: bool) -> Result<()> {
        // The window goes along with the mouse, so only places on the screen count.
        let mouse = (self.widgets[i].at.0 + x, self.widgets[i].at.1 + y);
        let from = self.px(DRAG_FROM);
        if let Some(held) = &mut self.held {
            let way = (mouse.0 - held.from.0, mouse.1 - held.from.1);
            if !held.drags && (way.0 as f32).hypot(way.1 as f32) >= from {
                held.drags = true;
                let kind = held.kind;
                self.bring_up(kind)?;
            }
            let Some(held) = self.held.as_ref().filter(|held| held.drags) else { return Ok(()) };
            let (at, kind) = ((held.at.0 + way.0, held.at.1 + way.1), held.kind);
            return self.widgets.iter().position(|widget| widget.kind == kind).map_or(Ok(()), |i| self.put(i, at));
        }
        if pressed && self.typing.as_ref().is_some_and(|typing| typing.kind == self.widgets[i].kind) {
            return self.place_caret(i, (x, y), true);
        }
        unsafe {
            let mut leaving = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.widgets[i].window,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut leaving);
        }
        let kind = self.widgets[i].kind;
        let entered = self.over.replace(kind) != Some(kind);
        let over = self.what_at(i, (x, y)).map(|what| (kind, what));
        if entered {
            self.hovered = over;
            return self.refresh(false);
        }
        self.hover(over)
    }

    pub(super) fn left(&mut self) -> Result<()> {
        (self.over, self.hovered) = (None, None);
        self.refresh(false)
    }

    pub(super) fn hover(&mut self, over: Option<(Kind, What)>) -> Result<()> {
        if over != self.hovered {
            self.hovered = over;
            self.refresh(false)?;
        }
        Ok(())
    }

    /// Lets it lie on top of the other widgets.
    fn bring_up(&mut self, kind: Kind) -> Result<()> {
        let Some(i) = self.widgets.iter().position(|widget| widget.kind == kind) else { return Ok(()) };
        let widget = self.widgets.remove(i);
        let children = self.root.Children()?;
        children.Remove(&widget.visual)?;
        children.InsertAtTop(&widget.visual)?;
        self.widgets.push(widget);
        if let Some(i) = self.state.shown.iter().position(|shown| shown.kind == kind) {
            let shown = self.state.shown.remove(i);
            self.state.shown.push(shown);
        }
        self.order();
        Ok(())
    }

    pub(super) fn end_hold(&mut self) -> Option<Held> {
        let held = self.held.take()?;
        let _ = unsafe { ReleaseCapture() };
        Some(held)
    }

    pub(super) fn release(&mut self, i: usize, at: (i32, i32)) -> Result<()> {
        let Some(held) = self.end_hold() else { return Ok(()) };
        if held.drags {
            return self.drop_at(held.kind);
        }
        match held.what.filter(|what| self.what_at(i, at) == Some(*what)) {
            Some(what) => self.act(held.kind, what, Some((i, at))),
            None => Ok(()),
        }
    }

    pub(super) fn drop_at(&mut self, kind: Kind) -> Result<()> {
        let Some(i) = self.widgets.iter().position(|widget| widget.kind == kind) else { return Ok(()) };
        let (size, area, unit) = (self.widgets[i].size, self.area_size(), self.unit);
        let (left, top) = self.widgets[i].at;
        let at = (left.min(area.0 - size.0).max(0), top.min(area.1 - size.1).max(0));
        if let Some(shown) = self.state.shown.iter_mut().find(|shown| shown.kind == kind) {
            shown.spot = Some(Spot::of(at, size, area, unit));
        }
        self.save();
        self.put(i, at)
    }

    // What clicks do.

    pub(super) fn act(&mut self, kind: Kind, what: What, clicked: Option<(usize, (i32, i32))>) -> Result<()> {
        let today = self.live.today;
        match what {
            What::Previous | What::PlayOrPause | What::Next => {
                let press = match what {
                    What::Previous => Press::Previous,
                    What::Next => Press::Next,
                    _ => Press::PlayOrPause,
                };
                match &self.test {
                    Some(test) => test.log(&format!("{press:?}")),
                    None => self.readings.press(press),
                }
                if let (What::PlayOrPause, Some(song)) = (what, &mut self.live.song) {
                    song.playing ^= true; // The player says so itself a moment later.
                }
            }
            What::Shake => {
                if self.may_move() {
                    self.live.shaking = SHAKE
                }
            }
            What::Pet => self.cheer(),
            What::StartOrPause => {
                self.state.focus.start_or_pause(self.live.now);
                self.save()
            }
            What::Task(i) => {
                if let Some(task) = self.state.tasks.get_mut(i) {
                    task.done ^= true;
                    self.save()
                }
            }
            What::Habit(i) => {
                if let Some(habit) = self.state.habits.get_mut(i) {
                    habit.toggle(today);
                    self.save()
                }
            }
            What::Minutes(step) => {
                self.state.focus = self.state.focus.step(step > 0);
                self.save()
            }
            What::RemoveTask(i) => return self.choose(kind, Choice::RemoveTask(i)),
            What::RemoveDone => return self.choose(kind, Choice::RemoveDone),
            What::Hide => return self.toggle(kind),
            What::Menu => self.asked_menu = Some(kind),
            What::Months(months) => self.live.months += months,
            What::ThisMonth => self.live.months = 0,
            What::Later { months, days } => {
                let mut countdown = self.state.countdown(today);
                countdown.day = dates::months_later(countdown.day, months) + days;
                self.state.countdown = Some(countdown);
                self.save();
            }
            What::Type(field) => {
                self.start_typing(kind, field);
                self.refresh(false)?;
                if let Some((i, at)) = clicked.filter(|_| field == Field::Note) {
                    self.place_caret(i, at, false)?;
                }
            }
        }
        self.refresh(false)
    }

    pub(super) fn entries(&self, i: usize, what: Option<What>) -> Vec<Entry<Choice>> {
        let mut entries = vec![];
        let kind = self.widgets[i].kind;
        match (kind, what) {
            (Kind::Focus, _) => {
                let minutes = self.state.focus.minutes;
                entries.extend([5, 15, 25, 50].map(|choice| {
                    Entry::checked(&format!("{choice} minutes"), choice == minutes, Choice::Minutes(choice))
                }));
                entries.push(Entry::new("Other minutes…", Choice::Do(What::Type(Field::Minutes))));
                entries.push(Entry::new("Start over", Choice::StartOver));
            }
            (Kind::Weather, _) if self.state.town.is_some() => {
                entries.push(Entry::new("Change town", Choice::Do(What::Type(Field::Town))));
                entries.push(Entry::new("Forget the town", Choice::ForgetTown));
            }
            (Kind::Tasks, what) => {
                if let Some(What::Task(i)) = what {
                    entries.push(Entry::new("Change task", Choice::Do(What::Type(Field::Task(i)))));
                    entries.push(Entry::new("Remove task", Choice::RemoveTask(i)));
                }
                if self.state.tasks.iter().any(|task| task.done) {
                    entries.push(Entry::new("Remove finished tasks", Choice::RemoveDone));
                }
            }
            (Kind::Habits, what) => {
                if let Some(What::Habit(i)) = what {
                    entries.push(Entry::new("Rename habit", Choice::Do(What::Type(Field::Habit(i)))));
                    entries.push(Entry::new("Remove habit", Choice::RemoveHabit(i)));
                }
                if self.state.habits.len() < MOST_HABITS {
                    entries.push(Entry::new("Add a habit", Choice::Do(What::Type(Field::NewHabit))));
                }
            }
            _ => (),
        }
        if !entries.is_empty() {
            entries.push(Entry::Line);
        }
        entries.push(Entry::checked("Widgets may move", self.state.movement, Choice::Movement));
        entries.push(Entry::new(format!("Hide {}", kind.name()), Choice::Hide(kind)));
        entries
    }

    pub(super) fn choose(&mut self, kind: Kind, choice: Choice) -> Result<()> {
        match choice {
            Choice::Do(what) => return self.act(kind, what, None),
            Choice::Hide(kind) => return self.toggle(kind),
            Choice::Minutes(minutes) => self.state.focus = Focus::new(minutes),
            Choice::StartOver => self.state.focus = Focus::new(self.state.focus.minutes),
            Choice::RemoveTask(i) => {
                if i < self.state.tasks.len() {
                    self.state.tasks.remove(i);
                }
            }
            Choice::RemoveDone => self.state.tasks.retain(|task| !task.done),
            Choice::RemoveHabit(i) => {
                if i < self.state.habits.len() {
                    self.state.habits.remove(i);
                }
            }
            Choice::ForgetTown => (self.state.town, self.live.weather) = (None, Report::Unknown),
            Choice::Movement => return self.toggle_movement(),
        }
        self.save();
        self.refresh(true)
    }
}
