//! Typing in the widgets: the caret, the keys and the letters.
use super::*;

const MOST_DIGITS: usize = 3;

impl Widgets {
    pub(super) fn start_typing(&mut self, kind: Kind, field: Field) {
        let name = match field {
            Field::Town => self.state.town.as_ref().map(|town| town.name.clone()),
            Field::Task(i) => self.state.tasks.get(i).map(|task| task.name.clone()),
            Field::Habit(i) => self.state.habits.get(i).map(|habit| habit.name.clone()),
            Field::Countdown => Some(self.state.countdown(self.live.today).name),
            Field::Note => Some(self.state.note.clone()),
            Field::Minutes => Some(self.state.focus.minutes.to_string()),
            Field::NewTask | Field::NewHabit => None,
        };
        self.typing = Some(Typing {
            kind,
            field,
            text: TextBox::with(&name.unwrap_or_default(), field == Field::Note),
            high: None,
        });
        if let Some(widget) = self.widgets.iter().find(|widget| widget.kind == kind).filter(|_| self.test.is_none()) {
            input::take_focus(widget.window);
        }
    }

    /// Returns the field if something was typed in it. An empty name changes nothing.
    pub(super) fn finish_typing(&mut self, keep: bool) -> Result<Option<Field>> {
        let Some(typing) = self.typing.take() else { return Ok(None) };
        self.live.typing = None;
        let name = typing.text.text().trim().to_string();
        let kept = keep && !name.is_empty();
        if kept {
            match typing.field {
                Field::Town => {
                    // Clicking away from the name that is already there is not a wish to look it up again.
                    if self.state.town.as_ref().is_none_or(|town| town.name != name) {
                        self.live.weather = Report::Looking;
                        self.state.town = None;
                        self.readings.find(name);
                    }
                }
                Field::Task(i) => {
                    if let Some(task) = self.state.tasks.get_mut(i) {
                        task.name = name
                    }
                }
                Field::NewTask => self.state.tasks.push(Task { name, done: false }),
                Field::Habit(i) => {
                    if let Some(habit) = self.state.habits.get_mut(i) {
                        habit.name = name
                    }
                }
                Field::NewHabit => self.state.habits.push(Habit { name, days: vec![] }),
                Field::Countdown => {
                    let day = self.state.countdown(self.live.today).day;
                    self.state.countdown = Some(crate::widget_state::Countdown { name, day });
                }
                Field::Minutes => {
                    // The same number is not a wish to start over.
                    if let Some(minutes) = name.parse().ok().filter(|minutes| *minutes != self.state.focus.minutes) {
                        self.state.focus = Focus::of(minutes);
                    }
                }
                Field::Note => (), // It is kept at each letter.
            }
            self.save();
        }
        self.refresh(false)?;
        Ok(kept.then_some(typing.field))
    }

    fn typing_place(&self, i: usize, field: Field) -> Place {
        self.card(i).place_of(What::Type(field)).unwrap_or_default().scaled(self.unit)
    }

    pub(super) fn place_caret(&mut self, i: usize, (x, y): (i32, i32), keep_anchor: bool) -> Result<()> {
        let Some(typing) = &self.typing else { return Ok(()) };
        let (text, place) = (typing.text.text(), self.typing_place(i, typing.field));
        let (x, y) = (x as f32 - place.x, y as f32 - place.y);
        let letter = if typing.field == Field::Note {
            self.note_text(&text)?.letter_at(&text, x, y)?
        } else {
            let laid = self.graphics.text(&text, Font::Text, self.px(TEXT), f32::MAX.min(100_000.0))?;
            laid.nearest_letter(
                &text,
                x + scrolled(laid.letter_start(&text, typing.text.caret)?, place.width - self.px(2.0 * INSET))
                    - self.px(INSET),
            )?
        };
        if let Some(typing) = &mut self.typing {
            typing.text.move_to(letter, keep_anchor);
        }
        self.refresh(false)
    }

    /// Goes to the line above or below.
    fn change_line(&mut self, down: bool, shift: bool) -> Result<()> {
        let Some(typing) = &self.typing else { return Ok(()) };
        let text = typing.text.text();
        let laid = self.note_text(&text)?;
        let caret = laid.letter_place(&text, typing.text.caret)?;
        let y = caret.y + caret.height * if down { 1.5 } else { -0.5 };
        let letter = if y < 0.0 {
            0
        } else if y > laid.height {
            usize::MAX
        } else {
            laid.letter_at(&text, caret.x, y)?
        };
        if let Some(typing) = &mut self.typing {
            typing.text.move_to(letter, shift);
        }
        Ok(())
    }

    pub(super) fn key(&mut self, key: VIRTUAL_KEY) -> Result<()> {
        let is_down = |key: VIRTUAL_KEY| self.test.is_none() && unsafe { GetKeyState(key.0 as i32) } < 0;
        let (shift, control) = (is_down(VK_SHIFT), is_down(VK_CONTROL) && !is_down(VK_MENU));
        let Some(typing) = &mut self.typing else { return Ok(()) };
        let (kind, is_note, before) = (typing.kind, typing.field == Field::Note, typing.text.text());
        match key {
            VK_ESCAPE => {
                self.finish_typing(false)?;
            }
            VK_RETURN if is_note => {
                typing.text.insert("\n");
                self.typed(&before)?
            }
            VK_RETURN => {
                // After a new task comes the next one.
                if self.finish_typing(true)? == Some(Field::NewTask) && self.state.tasks.len() < MOST_TASKS {
                    self.start_typing(kind, Field::NewTask);
                }
            }
            VK_UP | VK_DOWN if is_note => self.change_line(key == VK_DOWN, shift)?,
            _ => {
                let window = self.picture;
                match typing.text.press(key, shift, control) {
                    Typed::Nothing | Typed::Moved => (),
                    Typed::Changed => self.typed(&before)?,
                    Typed::Copy(text) => {
                        if self.test.is_none() {
                            input::set_clipboard_text(window, &text)
                        }
                    }
                    Typed::Cut(text) => {
                        if self.test.is_none() {
                            input::set_clipboard_text(window, &text);
                        }
                        self.typed(&before)?;
                    }
                    Typed::Paste => {
                        if let Some(text) = self.test.is_none().then(|| input::clipboard_text(window)).flatten() {
                            typing.text.insert(&text);
                            self.typed(&before)?;
                        }
                    }
                }
            }
        }
        self.refresh(false)
    }

    pub(super) fn letter(&mut self, unit: u16) -> Result<()> {
        let Some(typing) = &mut self.typing else { return Ok(()) };
        let units: Vec<u16> = typing.high.take().into_iter().chain([unit]).collect();
        if (0xD800..0xDC00).contains(&unit) {
            typing.high = Some(unit); // The other half of the letter comes next.
            return Ok(());
        }
        let text = String::from_utf16_lossy(&units);
        if text.chars().all(char::is_control) {
            return Ok(()); // Enter and the like come as keys too.
        }
        let (start, end) = typing.text.selection();
        if typing.field == Field::Minutes
            && (!text.chars().all(|letter| letter.is_ascii_digit())
                || typing.text.text().len() + start - end >= MOST_DIGITS)
        {
            return Ok(());
        }
        let before = typing.text.text();
        typing.text.insert(&text);
        self.typed(&before)?;
        self.refresh(false)
    }

    /// Keeps the note at each letter, as long as it fits on its sign.
    fn typed(&mut self, before: &str) -> Result<()> {
        let Some(typing) = self.typing.as_ref().filter(|typing| typing.field == Field::Note) else { return Ok(()) };
        let text = typing.text.text();
        if text.len() > before.len() && self.note_text(&text)?.height > self.px(HIGHEST_NOTE) {
            if let Some(typing) = &mut self.typing {
                typing.text = TextBox::with(before, true);
            }
            return Ok(());
        }
        self.state.note = text;
        self.save();
        Ok(())
    }
}
