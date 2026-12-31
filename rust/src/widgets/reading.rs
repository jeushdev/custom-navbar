//! What screen readers find on the widgets.
use super::*;
use crate::readable::{on_screen, Role, Thing};

pub(super) fn things_in(window: HWND) -> Option<Vec<Thing>> {
    with(|widgets| widgets.index(window).map(|i| widgets.things(i))).flatten()
}

impl Widgets {
    /// The pieces of a widget by their numbers, without those that only repeat another one.
    fn things(&self, i: usize) -> Vec<Thing> {
        let Widget { kind, window, .. } = self.widgets[i];
        let pieces = self.card(i).pieces;
        // A task's row already has its name, and so on.
        let is_named = |place: &Place| {
            let (x, y) = (place.x + 1.0, place.y + place.height / 2.0);
            pieces.iter().any(|piece| match piece {
                Piece::Area { place, what: What::Task(_) | What::Habit(_) | What::ThisMonth } => place.contains(x, y),
                _ => false,
            })
        };
        let things = pieces.iter().enumerate().filter_map(|(id, piece)| {
            let (name, role, place, has_focus) = match piece {
                // The single days say nothing without their columns.
                Piece::Text { size, .. } if kind == Kind::Calendar && *size < TEXT => return None,
                Piece::Text { text, place, .. } if text != "+" && !text.is_empty() && !is_named(place) => {
                    (text.clone(), Role::Text, place, false)
                }
                Piece::Button { text, place, what: Some(what), .. } => {
                    (self.name_of(kind, *what).unwrap_or(text.clone()), Role::Button, place, false)
                }
                Piece::Tool { place, what, .. } => (self.name_of(kind, *what)?, Role::Button, place, false),
                Piece::Area { place, what } if *what != What::PlayOrPause => {
                    let role = match what {
                        What::Task(i) => Role::Switch(self.state.tasks.get(*i)?.done),
                        What::Habit(i) => Role::Switch(self.state.habits.get(*i)?.days.contains(&self.live.today)),
                        _ => Role::Button,
                    };
                    (self.name_of(kind, *what)?, role, place, false)
                }
                Piece::Typing { field, place, text, .. } => {
                    let typing = self.typing.as_ref().filter(|typing| (typing.kind, typing.field) == (kind, *field));
                    let text = typing.map_or(text.clone(), |typing| typing.text.text());
                    (name_of_field(*field).into(), Role::Field(text), place, typing.is_some())
                }
                _ => return None,
            };
            Some(Thing::new(id, name, role, on_screen(window, place.scaled(self.unit))).focused(has_focus))
        });
        things.collect()
    }

    /// None for a button that has its name on it.
    fn name_of(&self, kind: Kind, what: What) -> Option<String> {
        let name = match what {
            What::Previous => "Previous",
            What::PlayOrPause if self.live.song.as_ref().is_some_and(|song| song.playing) => "Pause",
            What::PlayOrPause => "Play",
            What::Next => "Next",
            What::Shake => "Shake it",
            What::Pet => return Some(format!("Pet {}", kind.name())),
            What::Task(i) => return self.state.tasks.get(i).map(|task| task.name.clone()),
            What::Habit(i) => {
                let habit = self.state.habits.get(i)?;
                let streak = habit.streaks(self.live.today).last().copied().unwrap_or(0);
                return Some(format!("{}, {} in a row", habit.name, count_of_days(streak as i64)));
            }
            What::Months(..0) => "Month before",
            What::Months(_) => "Month after",
            What::ThisMonth => {
                let shown = dates::months_later(self.live.today, self.live.months);
                return Some(format!("{}, go to this month", dates::month_and_year(shown)));
            }
            What::Later { months, days } => match (months.signum(), days.signum()) {
                (-1, _) => "A month earlier",
                (1, _) => "A month later",
                (_, -1) => "A day earlier",
                _ => "A day later",
            },
            What::Minutes(..0) => "5 minutes less",
            What::Minutes(_) => "5 minutes more",
            What::Type(Field::Minutes) => "Change the minutes",
            What::RemoveTask(i) => return self.state.tasks.get(i).map(|task| format!("Remove {}", task.name)),
            What::Menu => return Some(format!("More for {}", kind.name())),
            What::Hide => return Some(format!("Hide {}", kind.name())),
            What::StartOrPause | What::RemoveDone | What::Type(_) => return None,
        };
        Some(name.into())
    }

    /// Acts like a click on a piece.
    pub(super) fn use_piece(&mut self, i: usize, id: usize) -> Result<()> {
        let what = match self.card(i).pieces.get(id) {
            Some(Piece::Button { what: Some(what), .. } | Piece::Tool { what, .. } | Piece::Area { what, .. }) => *what,
            Some(Piece::Typing { field, .. }) => What::Type(*field),
            _ => return Ok(()),
        };
        let is_typed = |typing: &Typing| what == What::Type(typing.field) && typing.kind == self.widgets[i].kind;
        if self.typing.as_ref().is_some_and(is_typed) {
            return Ok(());
        }
        let kind = self.widgets[i].kind;
        self.finish_typing(true)?;
        self.act(kind, what, None)
    }
}

fn name_of_field(field: Field) -> &'static str {
    match field {
        Field::Town => "Town",
        Field::Task(_) => "Task",
        Field::NewTask => "Add a task",
        Field::Habit(_) => "Habit",
        Field::NewHabit => "Add a habit",
        Field::Countdown => "What you are counting down to",
        Field::Note => "Note",
        Field::Minutes => "Minutes",
    }
}
