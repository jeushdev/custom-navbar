//! Typing, selecting and moving around in one line of text, or in several.
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Places are counted in characters. What is selected is between the anchor and the caret.
#[derive(Default, Debug)]
pub struct TextBox {
    letters: Vec<char>,
    pub caret: usize,
    pub anchor: usize,
    has_lines: bool,
}

/// What a key did.
#[derive(Debug, PartialEq)]
pub enum Typed {
    Nothing,
    Moved,
    Changed,
    Copy(String),
    Cut(String),
    Paste,
}

impl TextBox {
    /// With all of the text selected, or with the caret at the end of a text that may have several lines.
    pub fn with(text: &str, has_lines: bool) -> Self {
        let mut new = TextBox { has_lines, ..TextBox::default() };
        new.insert(text);
        if !has_lines {
            new.anchor = 0;
        }
        new
    }

    pub fn text(&self) -> String {
        self.letters.iter().collect()
    }

    pub fn clear(&mut self) {
        *self = TextBox::default();
    }

    pub fn is_empty(&self) -> bool {
        self.letters.is_empty()
    }

    /// The start and end of what is selected.
    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    fn selected(&self) -> String {
        let (start, end) = self.selection();
        self.letters[start..end].iter().collect()
    }

    /// Puts text in place of what is selected.
    pub fn insert(&mut self, text: &str) {
        let (start, end) = self.selection();
        let new: Vec<char> = text.chars().filter(|c| !c.is_control() || (self.has_lines && *c == '\n')).collect();
        self.caret = start + new.len();
        self.anchor = self.caret;
        self.letters.splice(start..end, new);
    }

    pub fn move_to(&mut self, place: usize, keep_anchor: bool) {
        self.caret = place.min(self.letters.len());
        if !keep_anchor {
            self.anchor = self.caret;
        }
    }

    pub fn select_all(&mut self) {
        (self.anchor, self.caret) = (0, self.letters.len());
    }

    pub fn press(&mut self, key: VIRTUAL_KEY, shift: bool, control: bool) -> Typed {
        let (start, end) = self.selection();
        let has_selection = start < end;
        match key {
            VK_LEFT | VK_RIGHT => {
                let left = key == VK_LEFT;
                let to = match (has_selection && !shift, control) {
                    (true, _) => {
                        if left {
                            start
                        } else {
                            end
                        }
                    }
                    (_, true) => self.word(left),
                    _ => {
                        if left {
                            self.caret.saturating_sub(1)
                        } else {
                            self.caret + 1
                        }
                    }
                };
                self.move_to(to, shift);
                Typed::Moved
            }
            VK_HOME => {
                let start =
                    if control { None } else { self.letters[..self.caret].iter().rposition(|letter| *letter == '\n') };
                self.move_to(start.map_or(0, |i| i + 1), shift);
                Typed::Moved
            }
            VK_END => {
                let end =
                    if control { None } else { self.letters[self.caret..].iter().position(|letter| *letter == '\n') };
                self.move_to(end.map_or(usize::MAX, |i| self.caret + i), shift);
                Typed::Moved
            }
            VK_BACK | VK_DELETE => {
                if !has_selection {
                    let left = key == VK_BACK;
                    self.anchor = if control {
                        self.word(left)
                    } else if left {
                        self.caret.saturating_sub(1)
                    } else {
                        (self.caret + 1).min(self.letters.len())
                    };
                }
                if self.caret == self.anchor {
                    return Typed::Nothing;
                }
                self.insert("");
                Typed::Changed
            }
            VK_A if control => {
                self.select_all();
                Typed::Moved
            }
            VK_C if control && has_selection => Typed::Copy(self.selected()),
            VK_X if control && has_selection => {
                let cut = self.selected();
                self.insert("");
                Typed::Cut(cut)
            }
            VK_V if control => Typed::Paste,
            _ => Typed::Nothing,
        }
    }

    /// The start of the word to the left, or of the next one to the right.
    fn word(&self, left: bool) -> usize {
        let is_space = |i: usize| self.letters[i].is_whitespace();
        let mut at = self.caret;
        if left {
            while at > 0 && is_space(at - 1) {
                at -= 1;
            }
            while at > 0 && !is_space(at - 1) {
                at -= 1;
            }
        } else {
            while at < self.letters.len() && !is_space(at) {
                at += 1;
            }
            while at < self.letters.len() && is_space(at) {
                at += 1;
            }
        }
        at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_like_any_text_box() {
        let mut text = TextBox::default();
        text.insert("night light");
        assert_eq!(text.press(VK_BACK, false, true), Typed::Changed);
        assert_eq!(text.text(), "night ");
        text.press(VK_HOME, false, false);
        text.press(VK_RIGHT, true, false);
        text.insert("L\n");
        assert_eq!((text.text().as_str(), text.caret), ("Light ", 1));
        assert_eq!(text.press(VK_A, false, true), Typed::Moved);
        assert_eq!(text.press(VK_X, false, true), Typed::Cut("Light ".into()));
        assert_eq!(text.press(VK_BACK, false, false), Typed::Nothing);
        assert!(text.is_empty());
    }

    #[test]
    fn keeps_lines_where_they_are_wanted() {
        let mut text = TextBox::with("one\r\ntwo", true);
        assert_eq!((text.text().as_str(), text.selection()), ("one\ntwo", (7, 7)));
        text.press(VK_HOME, false, false);
        assert_eq!(text.caret, 4);
        text.press(VK_LEFT, false, false);
        text.press(VK_HOME, true, false);
        assert_eq!(text.selection(), (0, 3));
        let name = TextBox::with("Beach\ntrip", false);
        assert_eq!((name.text().as_str(), name.selection()), ("Beachtrip", (0, 9)));
    }

    #[test]
    fn leaves_a_selection_on_the_side_of_the_key() {
        let mut text = TextBox::default();
        text.insert("abc def");
        text.press(VK_LEFT, true, true);
        assert_eq!(text.selection(), (4, 7));
        text.press(VK_LEFT, false, false);
        assert_eq!(text.selection(), (4, 4));
    }
}
