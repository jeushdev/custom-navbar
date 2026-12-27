//! A scene that somebody made: 14 colors, a few choices and three small drawings. It is kept and shared as text. That text
//! can come from anywhere, so `Design::read` checks all of it, and says in plain words what is wrong.
use crate::look::Tint;
use crate::scene::SceneKind;
use crate::starters::Starter;
use serde_json::{json, Map, Value};
use std::sync::Arc;

/// The colors a scene has: the letter for each in a drawing, its name in the text, and its group and name for people. A
/// drawing holds these letters and never colors, so any drawing fits any scene.
pub const SLOTS: [(u8, &str, &str, &str); 14] = [
    (b'1', "landTop", "Land", "Top"),
    (b'2', "landMiddle", "Land", "Middle"),
    (b'3', "landDeep", "Land", "Deep"),
    (b'4', "leafLight", "Plants", "Light leaf"),
    (b'5', "leaf", "Plants", "Leaf"),
    (b'6', "wood", "Plants", "Wood"),
    (b'f', "petal", "Flowers", "Petal"),
    (b'F', "petalDark", "Flowers", "Dark petal"),
    (b'7', "friend", "Friend", "Body"),
    (b'8', "friendShade", "Friend", "Shade"),
    (b'9', "friendExtra", "Friend", "Extra"),
    (b'y', "glow", "Details", "Glow"),
    (b'k', "dark", "Details", "Dark"),
    (b'w', "light", "Details", "Light"),
];

const VERSION: u64 = 1;
/// How the request for an AI chat begins.
const REQUEST: &str = "Please make a pixel art scene for Dockcraft, a dock for the Windows desktop.";
const LONGEST_NAME: usize = 28;
const LONGEST_TEXT: usize = 50_000;
/// A drawing that is larger than its place, but not larger than this, is made smaller.
const LARGEST_DRAWING: usize = 64;

/// A choice of a scene, with the word for it in the text and its name for people.
macro_rules! choices {
    ($(#[$about:meta])* $kind:ident: $($value:ident = $word:literal $name:literal),+) => {
        $(#[$about])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum $kind { $($value),+ }
        impl $kind {
            pub const ALL: &'static [$kind] = &[$($kind::$value),+];
            pub fn word(self) -> &'static str {
                match self { $($kind::$value => $word),+ }
            }
            pub fn name(self) -> &'static str {
                match self { $($kind::$value => $name),+ }
            }
        }
    };
}
choices!(Ground: Mounds = "mounds" "Mounds", Steps = "steps" "Steps", Carpet = "carpet" "Petals", Dunes = "dunes" "Dunes",
    Craters = "craters" "Craters", Bricks = "bricks" "Castle wall");
choices!(Hanging: Icicles = "icicles" "Icicles", Vines = "vines" "Vines", Strands = "strands" "Blossoms",
    Lights = "lights" "Lights", Kelp = "kelp" "Kelp", Roots = "roots" "Roots", None = "none" "Nothing");
choices!(
    /// What moves in the air.
    Air: Snow = "snow" "Snow", Fireflies = "fireflies" "Fireflies", Petals = "petals" "Petals",
    Bubbles = "bubbles" "Bubbles", Rain = "rain" "Rain", Stars = "stars" "Stars", None = "none" "Nothing");
choices!(AltTab: Posts = "posts" "On signposts", Train = "train" "On a train", Branch = "branch" "Under a branch");
choices!(
    /// What the friend does as the battery runs low.
    LowBattery: Melt = "melt" "Melts", Fade = "fade" "Fades", Sink = "sink" "Sinks in");
choices!(Part: Friend = "friend" "Friend", Tall = "tall" "Tall thing", Small = "small" "Small thing");

impl Part {
    /// The most columns and rows that its drawing can have.
    pub fn size(self) -> (usize, usize) {
        match self {
            Part::Friend => (14, 14),
            Part::Tall => (16, 17),
            Part::Small => (7, 9),
        }
    }
}

fn tint_word(tint: Tint) -> &'static str {
    ["charcoal", "night", "forest", "plum", "cocoa", "black"][tint as usize]
}

/// Rows of letters from `SLOTS`, all equally long, with dots where nothing is drawn.
pub type Drawing = Vec<Vec<u8>>;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Design {
    pub name: String,
    /// As 0xFFrrggbb, in the order of `SLOTS`.
    pub colors: [u32; 14],
    pub ground: Ground,
    pub hanging: Hanging,
    pub air: Air,
    pub alt_tab: AltTab,
    pub low_battery: LowBattery,
    pub glass: Tint,
    /// The friend, the tall thing and the small thing, each as large as its part can be.
    drawings: [Drawing; 3],
}

/// What the dock is dressed in: one of the scenes that come with it, or one that somebody made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Theme {
    Ready(SceneKind),
    Own(Arc<Design>),
}

impl Theme {
    pub fn own(&self) -> Option<&Arc<Design>> {
        match self {
            Theme::Ready(_) => None,
            Theme::Own(design) => Some(design),
        }
    }
}

impl From<SceneKind> for Theme {
    fn from(kind: SceneKind) -> Self {
        Theme::Ready(kind)
    }
}

impl From<&Starter> for Design {
    fn from(start: &Starter) -> Self {
        let drawing =
            |rows: &[&str], part| fitted(trimmed(&rows.iter().map(|row| row.bytes().collect()).collect()), part);
        Design {
            name: start.name.into(),
            colors: start.colors.map(|color| 0xFF00_0000 | color),
            ground: start.ground,
            hanging: start.hanging,
            air: start.air,
            alt_tab: start.alt_tab,
            low_battery: start.low_battery,
            glass: start.glass,
            drawings: [
                drawing(start.friend, Part::Friend),
                drawing(start.tall, Part::Tall),
                drawing(start.small, Part::Small),
            ],
        }
    }
}

impl Design {
    /// The color of a letter. Anything unknown is see-through.
    pub fn color(&self, letter: u8) -> u32 {
        SLOTS.iter().position(|slot| slot.0 == letter).map_or(0, |i| self.colors[i])
    }

    pub fn drawing(&self, part: Part) -> &Drawing {
        &self.drawings[part as usize]
    }

    pub fn set_drawing(&mut self, part: Part, drawing: Drawing) {
        self.drawings[part as usize] = fitted(trimmed(&drawing), part);
    }

    /// Changes one spot of a drawing. Nothing happens beside it.
    pub fn set_dot(&mut self, part: Part, x: usize, y: usize, letter: u8) {
        if let Some(dot) = self.drawings[part as usize].get_mut(y).and_then(|row| row.get_mut(x)) {
            *dot = letter;
        }
    }

    /// The scene as text, to keep or to give to somebody.
    pub fn text(&self) -> String {
        let colors: Map<String, Value> = SLOTS
            .iter()
            .zip(self.colors)
            .map(|((_, name, ..), color)| (name.to_string(), format!("#{:06x}", color & 0xFF_FFFF).into()))
            .collect();
        let drawings: Map<String, Value> = Part::ALL
            .iter()
            .map(|part| {
                let rows = trimmed(self.drawing(*part));
                (part.word().into(), rows.iter().map(|row| String::from_utf8_lossy(row).into_owned()).collect())
            })
            .collect();
        let all = json!({
            "dockscene": VERSION,
            "name": self.name,
            "colors": colors,
            "ground": self.ground.word(),
            "hanging": self.hanging.word(),
            "air": self.air.word(),
            "altTab": self.alt_tab.word(),
            "lowBattery": self.low_battery.word(),
            "glass": tint_word(self.glass),
            "drawings": drawings,
        });
        format!("{all:#}")
    }

    /// Reads a scene out of text, which may have other words around it. The error is a sentence for people.
    pub fn read(text: &str) -> Result<Design, String> {
        if text.len() > LONGEST_TEXT {
            return Err("This is too long to be a scene.".into());
        }
        let all = object_in(text)?;
        if all.get("dockscene").and_then(Value::as_u64).is_some_and(|version| version > VERSION) {
            return Err("This scene was made with a newer Dockcraft. Update this one to open it.".into());
        }
        let mut colors = [0; 14];
        for ((_, word, group, name), color) in SLOTS.iter().zip(&mut colors) {
            let wanted = format!("“{word}” ({group}: {})", name.to_lowercase());
            let Some(value) = all.get("colors").and_then(|colors| colors.get(word)) else {
                return Err(format!("The color {wanted} is missing."));
            };
            *color = value
                .as_str()
                .and_then(read_color)
                .ok_or_else(|| format!("The color {wanted} should look like #ff8800."))?;
        }
        let drawing = |part: Part| {
            let value = all.get("drawings").and_then(|drawings| drawings.get(part.word()));
            read_drawing(value, part)
        };
        Ok(Design {
            name: clean_name(all.get("name").and_then(Value::as_str).unwrap_or_default()),
            colors,
            ground: choice(&all, "ground", Ground::ALL, Ground::word)?,
            hanging: choice(&all, "hanging", Hanging::ALL, Hanging::word)?,
            air: choice(&all, "air", Air::ALL, Air::word)?,
            alt_tab: choice(&all, "altTab", AltTab::ALL, AltTab::word)?,
            low_battery: choice(&all, "lowBattery", LowBattery::ALL, LowBattery::word)?,
            glass: choice(&all, "glass", &Tint::ALL, tint_word)?,
            drawings: [drawing(Part::Friend)?, drawing(Part::Tall)?, drawing(Part::Small)?],
        })
    }

    /// What someone can give to any AI chat to get a scene back. It holds the rules and an example.
    pub fn request(wish: &str, example: &Design) -> String {
        let letters: Vec<String> = SLOTS
            .iter()
            .map(|(letter, word, group, name)| {
                format!("{} = {word} ({}: {})", *letter as char, group.to_lowercase(), name.to_lowercase())
            })
            .collect();
        let sizes: Vec<String> = Part::ALL
            .iter()
            .map(|part| {
                let (columns, rows) = part.size();
                let what = match part {
                    Part::Friend => "a character with a face, who lives in the scene",
                    Part::Tall => "something tall that stands there, such as a tree or a tower",
                    Part::Small => "something small, such as a flower or a shell",
                };
                format!("- {}: {what}. At most {columns} letters wide and {rows} rows high.", part.word())
            })
            .collect();
        let words = |all: Vec<&str>| all.join(", ");
        let wish = if wish.trim().is_empty() { "Surprise me with something cozy." } else { wish.trim() };
        format!(
            "{REQUEST}\n\n\
             This is what I would like: {wish}\n\n\
             Answer with one block of JSON like the example at the end, and nothing else. The rules:\n\n\
             Colors are 14 values such as \"#ff8800\". The glass behind the scene is dark, so the land, the friend and the \
             petals need to be bright enough to stand out.\n\n\
             The three drawings are lists of rows. Each letter is one pixel, and a dot is empty. All rows of a drawing are \
             equally long. The letters stand for the colors:\n{}\n\n\
             The drawings:\n{}\n\
             Give the drawings a clear outline that is easy to recognize when it is tiny, light from the top left, shade \
             on the right side, and let them stand on their lowest row.\n\n\
             The choices:\n\
             - ground: {}\n- hanging (from a dock at the top of the screen): {}\n- air (what moves): {}\n\
             - altTab (how open windows are shown): {}\n- lowBattery (what the friend does): {}\n- glass: {}\n\n\
             The name has at most {LONGEST_NAME} letters.\n\nAn example:\n{}\n",
            letters.join("\n"),
            sizes.join("\n"),
            words(Ground::ALL.iter().map(|one| one.word()).collect()),
            words(Hanging::ALL.iter().map(|one| one.word()).collect()),
            words(Air::ALL.iter().map(|one| one.word()).collect()),
            words(AltTab::ALL.iter().map(|one| one.word()).collect()),
            words(LowBattery::ALL.iter().map(|one| one.word()).collect()),
            words(Tint::ALL.iter().map(|one| tint_word(*one)).collect()),
            example.text(),
        )
    }
}

/// A name without line breaks and not too long.
pub fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|letter| !letter.is_control()).take(LONGEST_NAME).collect();
    let name = name.trim();
    if name.is_empty() {
        "My scene".into()
    } else {
        name.into()
    }
}

pub fn read_color(text: &str) -> Option<u32> {
    let digits = text.trim().trim_start_matches('#');
    let is_color = digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit());
    is_color.then(|| u32::from_str_radix(digits, 16).ok()).flatten().map(|color| 0xFF00_0000 | color)
}

/// The last scene in a text. Chats like to put words around it, use curly quotes or leave a comma too many.
fn object_in(text: &str) -> Result<Map<String, Value>, String> {
    let is_scene = |all: &Map<String, Value>| {
        all.contains_key("dockscene") || (all.contains_key("colors") && all.contains_key("drawings"))
    };
    let first = |text: &str| serde_json::Deserializer::from_str(text).into_iter::<Map<String, Value>>().next();
    let (mut scenes, mut from) = (vec![], 0);
    while let Some(start) = text[from..].find('{').map(|at| from + at) {
        let mut objects = serde_json::Deserializer::from_str(&text[start..]).into_iter::<Map<String, Value>>();
        from = start + 1;
        if let Some(Ok(object)) = objects.next() {
            from = start + objects.byte_offset();
            if is_scene(&object) {
                scenes.push(object);
            }
        }
    }
    if text.contains(REQUEST) && scenes.len() == 1 {
        return Err("This is the request itself. Paste it in an AI chat first, then copy what it answers.".into());
    }
    if let Some(scene) = scenes.pop() {
        return Ok(scene);
    }
    const NONE: &str = "There is no scene in this text.";
    let inside = text.find("dockscene").or_else(|| text.find("drawings").and(text.find("colors"))).ok_or(NONE)?;
    let start = text[..inside].rfind('{').ok_or(NONE)?;
    let mut tidy = String::with_capacity(text.len());
    for letter in text[start..].replace(['“', '”'], "\"").chars() {
        if matches!(letter, '}' | ']') {
            tidy.truncate(tidy.trim_end().trim_end_matches(',').len());
        }
        tidy.push(letter);
    }
    match first(&tidy) {
        Some(Ok(scene)) if is_scene(&scene) => Ok(scene),
        _ => Err("This scene is not complete. Copy all of it, from { to }.".into()),
    }
}

fn choice<T: Copy>(
    all: &Map<String, Value>,
    name: &str,
    choices: &[T],
    word: impl Fn(T) -> &'static str,
) -> Result<T, String> {
    let words = || choices.iter().map(|choice| word(*choice)).collect::<Vec<_>>().join(", ");
    let Some(chosen) = all.get(name) else { return Err(format!("“{name}” is missing. It can be {}.", words())) };
    let chosen = chosen.as_str().unwrap_or_default().trim();
    choices
        .iter()
        .find(|choice| word(**choice).eq_ignore_ascii_case(chosen))
        .copied()
        .ok_or_else(|| format!("“{name}” can only be {}.", words()))
}

fn read_drawing(value: Option<&Value>, part: Part) -> Result<Drawing, String> {
    let name = part.word();
    let Some(rows) = value.and_then(Value::as_array) else {
        return Err(format!("The drawing “{name}” is missing."));
    };
    let rows: Option<Vec<&str>> = rows.iter().map(Value::as_str).collect();
    let rows = rows.ok_or_else(|| format!("The drawing “{name}” should be a list of rows of letters."))?;
    if rows.len() > LARGEST_DRAWING || rows.iter().any(|row| row.chars().count() > LARGEST_DRAWING) {
        let (columns, high) = part.size();
        return Err(format!("The drawing “{name}” is too large. It can be {columns} wide and {high} high."));
    }
    let mut drawing = vec![];
    for row in rows {
        let mut letters = vec![];
        for letter in row.chars() {
            letters.push(match letter {
                '.' | ' ' => b'.',
                letter if SLOTS.iter().any(|slot| slot.0 as char == letter) => letter as u8,
                other => return Err(format!("The drawing “{name}” has a “{other}”, which is not one of the colors.")),
            });
        }
        drawing.push(letters);
    }
    let longest = drawing.iter().map(Vec::len).max().unwrap_or(0);
    drawing.iter_mut().for_each(|row| row.resize(longest, b'.'));
    let (columns, high) = part.size();
    Ok(fitted(shrunk(&trimmed(&drawing), columns, high), part))
}

/// Without the empty rows and columns around it. A drawing with nothing in it becomes one empty spot.
pub fn trimmed(drawing: &Drawing) -> Drawing {
    let rows: Vec<usize> = (0..drawing.len()).filter(|y| drawing[*y].iter().any(|letter| *letter != b'.')).collect();
    let wide = drawing.iter().map(Vec::len).min().unwrap_or(0);
    let columns: Vec<usize> = (0..wide).filter(|x| drawing.iter().any(|row| row[*x] != b'.')).collect();
    let (Some(top), Some(bottom), Some(left), Some(right)) =
        (rows.first(), rows.last(), columns.first(), columns.last())
    else {
        return vec![vec![b'.']];
    };
    drawing[*top..=*bottom].iter().map(|row| row[*left..=*right].to_vec()).collect()
}

/// A copy that is at most this wide and high. Each spot keeps the color that is used most there.
pub fn shrunk(drawing: &Drawing, widest: usize, highest: usize) -> Drawing {
    let (high, wide) = (drawing.len(), drawing.first().map_or(0, Vec::len));
    if high <= highest && wide <= widest {
        return drawing.clone();
    }
    let times = (highest as f64 / high as f64).min(widest as f64 / wide as f64);
    let size = |long: usize, most: usize| ((long as f64 * times).round() as usize).clamp(1, most.max(1));
    let (new_high, new_wide) = (size(high, highest), size(wide, widest));
    let span = |i: usize, from: usize, to: usize| i * from / to..((i + 1) * from).div_ceil(to);
    (0..new_high)
        .map(|y| {
            (0..new_wide)
                .map(|x| {
                    let mut counts = [0u32; 14];
                    let mut all = 0;
                    for row in &drawing[span(y, high, new_high)] {
                        for letter in &row[span(x, wide, new_wide)] {
                            all += 1;
                            if let Some(slot) = SLOTS.iter().position(|slot| slot.0 == *letter) {
                                counts[slot] += 1;
                            }
                        }
                    }
                    let drawn: u32 = counts.iter().sum();
                    let most = (0..14).rev().max_by_key(|slot| counts[*slot]).unwrap_or(0);
                    if drawn * 5 < all * 2 || drawn == 0 {
                        b'.'
                    } else {
                        SLOTS[most].0
                    }
                })
                .collect()
        })
        .collect()
}

/// Brings a drawing to the full size of its part: in the middle, standing on the lowest row.
fn fitted(drawing: Drawing, part: Part) -> Drawing {
    let (columns, high) = part.size();
    let wide = drawing.iter().map(Vec::len).max().unwrap_or(0);
    let left = columns.saturating_sub(wide) / 2;
    let mut rows = vec![vec![b'.'; columns]; high.saturating_sub(drawing.len())];
    for row in &drawing[drawing.len().saturating_sub(high)..] {
        let mut new = vec![b'.'; left];
        new.extend(row);
        new.resize(columns, b'.');
        rows.push(new);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::starters::STARTERS;

    fn reef() -> Design {
        Design::from(&STARTERS[0])
    }

    #[test]
    fn every_starter_survives_being_text() {
        for start in &STARTERS {
            let design = Design::from(start);
            assert_eq!(Design::read(&design.text()).as_ref(), Ok(&design));
            let used = Part::ALL.iter().flat_map(|part| design.drawing(*part).concat()).filter(|dot| *dot != b'.');
            assert!(used.into_iter().all(|dot| design.color(dot) != 0), "{}", design.name);
            assert!(design.text().len() < 2_500, "{} is small enough for a chat", design.name);
        }
    }

    #[test]
    fn finds_the_scene_in_the_answer_of_a_chat() {
        let text = reef().text();
        let chatty = format!("Here is your scene {{enjoy}}:\n```json\n{text}\n```\nHave fun!");
        assert_eq!(Design::read(&chatty), Ok(reef()));
        let sloppy =
            text.replace("\"dunes\"", "“Dunes”").replace("\"night\",", "\"night\" ,").replacen("\n}", ",\n}", 1);
        assert_eq!(Design::read(&sloppy), Ok(reef()));
    }

    #[test]
    fn says_in_plain_words_what_is_wrong() {
        let text = reef().text();
        let problem = |from: &str, to: &str| {
            assert!(text.contains(from), "{from}");
            Design::read(&text.replacen(from, to, 1)).unwrap_err()
        };
        assert_eq!(problem("landTop", "land"), "The color “landTop” (Land: top) is missing.");
        assert_eq!(problem("#f3dca2", "yellow"), "The color “landTop” (Land: top) should look like #ff8800.");
        assert_eq!(problem("dunes", "sand"), "“ground” can only be mounds, steps, carpet, dunes, craters, bricks.");
        assert_eq!(problem("\"tall\"", "\"tower\""), "The drawing “tall” is missing.");
        assert_eq!(problem("9999999", "999Z999"), "The drawing “small” has a “Z”, which is not one of the colors.");
        assert!(problem("\"dockscene\": 1", "\"dockscene\": 2").contains("newer Dockcraft"));
        assert!(Design::read("hello").unwrap_err().contains("no scene"));
        assert!(Design::read("{\"a\": 1}").unwrap_err().contains("no scene"));
        assert!(Design::read(&text[..text.len() / 2]).is_err());
        assert!(Design::read(&"{".repeat(60_000)).unwrap_err().contains("too long"));
        assert!(Design::read(&"[".repeat(40_000)).is_err());
    }

    #[test]
    fn makes_a_drawing_that_is_too_large_smaller() {
        let mut value: Value = serde_json::from_str(&reef().text()).unwrap();
        value["drawings"]["small"] = json!(["7".repeat(20), "7".repeat(20), "7".repeat(20), "7".repeat(4)]);
        let design = Design::read(&value.to_string()).unwrap();
        assert_eq!(trimmed(design.drawing(Part::Small)), vec![vec![b'7'; 7]]);
        value["drawings"]["small"] = json!(["7".repeat(65)]);
        assert!(Design::read(&value.to_string()).unwrap_err().contains("too large"));
        value["drawings"]["small"] = json!([]);
        assert!(Design::read(&value.to_string()).is_ok(), "an empty drawing is fine");
    }

    #[test]
    fn asks_for_a_scene_with_all_it_takes() {
        let request = Design::request("a rainy night in Tokyo", &reef());
        assert!(request.contains("a rainy night in Tokyo") && request.contains(&reef().text()));
        for word in SLOTS.iter().map(|slot| slot.1).chain(Air::ALL.iter().map(|air| air.word())) {
            assert!(request.contains(word), "{word}");
        }
        assert!(Design::request(" ", &reef()).contains("Surprise me"));
        assert!(Design::read(&request).unwrap_err().contains("request itself"));
        let moon = Design::from(&STARTERS[2]);
        assert_eq!(Design::read(&format!("{request}\n{}", moon.text())), Ok(moon), "a whole chat was copied");
    }

    #[test]
    fn names_stay_short_and_on_one_line() {
        assert_eq!(clean_name(" Beach\n trip "), "Beach trip");
        assert_eq!(clean_name(" \t"), "My scene");
        assert_eq!(clean_name(&"a".repeat(90)).len(), LONGEST_NAME);
    }
}
