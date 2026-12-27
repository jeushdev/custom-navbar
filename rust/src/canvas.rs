//! A small picture to draw pixel art on, in the colors of the scenery.

/// Rows of palette letters, with dots where nothing is drawn.
pub type Rows = [&'static str];

/// Pixels as plain 0xAARRGGBB.
#[derive(Clone, PartialEq)]
pub struct Canvas {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Self {
        Canvas { width, height, pixels: vec![0; (width * height) as usize] }
    }

    pub fn clear(&mut self) {
        self.pixels.fill(0);
    }

    /// Fills a block with a color of the scenery. 'x' is a faint white, for what is off or empty.
    pub fn fill(&mut self, x: impl Into<f64>, y: impl Into<f64>, ink: u8, columns: i32, rows: i32) {
        self.fill_color(x, y, color(ink), columns, rows);
    }

    pub fn dot(&mut self, x: impl Into<f64>, y: impl Into<f64>, ink: u8) {
        self.fill(x, y, ink, 1, 1);
    }

    /// Fills a block with 0xAARRGGBB, in place of what was there.
    pub fn fill_color(&mut self, x: impl Into<f64>, y: impl Into<f64>, argb: u32, columns: i32, rows: i32) {
        self.change(x.into(), y.into(), columns, rows, |_| argb);
    }

    /// Lays a color over a block. What is behind a see-through color stays visible.
    pub fn blend(&mut self, x: impl Into<f64>, y: impl Into<f64>, argb: u32, columns: i32, rows: i32) {
        self.change(x.into(), y.into(), columns, rows, |under| mix(argb, under));
    }

    fn change(&mut self, x: f64, y: f64, columns: i32, rows: i32, change: impl Fn(u32) -> u32) {
        let (left, top) = (round(x), round(y));
        for y in top.max(0)..(top + rows).min(self.height) {
            for x in left.max(0)..(left + columns).min(self.width) {
                let pixel = &mut self.pixels[(y * self.width + x) as usize];
                *pixel = change(*pixel);
            }
        }
    }

    /// The pixels with their colors multiplied by their opacity, as Windows wants them.
    pub fn premultiplied(&self) -> Vec<u32> {
        self.pixels
            .iter()
            .map(|pixel| {
                let [alpha, r, g, b] = pixel.to_be_bytes().map(u32::from);
                u32::from_be_bytes([alpha, times(r, alpha), times(g, alpha), times(b, alpha)].map(|part| part as u8))
            })
            .collect()
    }

    pub fn erase(&mut self, x: i32, y: i32) {
        if x >= 0 && x < self.width && y >= 0 && y < self.height {
            self.pixels[(y * self.width + x) as usize] = 0;
        }
    }

    pub fn sprite(&mut self, rows: &[&str], x: i32, bottom: i32) {
        for (row, y) in rows.iter().zip(bottom - rows.len() as i32 + 1..) {
            for (ink, x) in row.bytes().zip(x..) {
                if ink != b'.' {
                    self.dot(x, y, ink);
                }
            }
        }
    }

    /// A round cluster lit from the top left, with a ragged edge.
    pub fn blossom(&mut self, center_x: impl Into<f64>, center_y: impl Into<f64>, radius: f64) {
        if radius < 0.5 {
            return;
        }
        let (center_x, center_y, reach) = (center_x.into(), center_y.into(), radius.ceil() as i32);
        for y in -reach..=reach {
            for x in -reach..=reach {
                let (distance, noise) = ((x * x + y * y) as f64, noise(x + 50, y + 50));
                if distance > radius * radius + 1.0 || (distance > (radius - 1.0) * (radius - 1.0) && noise % 3 == 0) {
                    continue;
                }
                let shade = (x as f64 * 0.5 + y as f64) / radius + (noise % 5) as f64 * 0.12 - 0.24;
                let ink = if shade < -0.6 {
                    b'l'
                } else if shade < 0.1 {
                    b'p'
                } else if shade < 0.65 {
                    b'q'
                } else {
                    b'Q'
                };
                self.dot(center_x + x as f64, center_y + y as f64, ink);
            }
        }
    }
}

fn times(part: u32, by: u32) -> u32 {
    (part * by + 127) / 255
}

fn mix(over: u32, under: u32) -> u32 {
    let ([alpha, over @ ..], [beta, under @ ..]) =
        (over.to_be_bytes().map(u32::from), under.to_be_bytes().map(u32::from));
    let behind = times(beta, 255 - alpha);
    let all = alpha + behind;
    if all == 0 {
        return 0;
    }
    let [r, g, b] = [0, 1, 2].map(|i| ((over[i] * alpha + under[i] * behind + all / 2) / all) as u8);
    u32::from_be_bytes([all as u8, r, g, b])
}

pub fn color(ink: u8) -> u32 {
    match ink {
        b'x' => 0x38ffffff,
        b'w' => 0xfff6f8fc,
        b's' => 0xffc3d0e2,
        b'i' => 0xffa9cdec,
        b'k' => 0xff2b2f38,
        b'o' => 0xffe8804a,
        b'r' => 0xffd9573f,
        b'g' => 0xff6cc24a,
        b'G' => 0xff3f8f35,
        b'd' => 0xff8a5a3a,
        b'D' => 0xff6b432a,
        b'y' => 0xfff4c542,
        b'p' => 0xfff7b6cc,
        b'q' => 0xffe58bae,
        b'l' => 0xffffe3ec,
        b'b' => 0xff6e4536,
        b'B' => 0xff523126,
        b't' => 0xff9aa3ad,
        b'T' => 0xff6f7882,
        b'e' => 0xff2f6b4a,
        b'c' => 0xffefe2cc,
        b'a' => 0xff93654a,
        b'Q' => 0xffc4648f,
        b'R' => 0xffa83a2c,
        b'u' => 0xff4f93c4,
        b'U' => 0xff35709c,
        _ => unreachable!("no color {}", ink as char),
    }
}

/// The same two numbers always give the same result, so a picture looks the same each time it is drawn.
pub fn noise(x: i32, y: i32) -> i32 {
    let n = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263)) as u32;
    let n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) & 0xFFFF) as i32
}

pub fn round(value: f64) -> i32 {
    (value + 0.5).floor() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_see_through_colors_and_stays_inside() {
        let mut canvas = Canvas::new(3, 1);
        canvas.fill(-3, -3, b'k', 4, 4);
        assert_eq!(canvas.pixels, [0xff2b2f38, 0, 0]);
        canvas.blend(0, 0, 0x80ffffff, 2, 9);
        assert_eq!(canvas.pixels, [0xff95979c, 0x80ffffff, 0]);
        assert_eq!(canvas.premultiplied(), [0xff95979c, 0x80808080, 0]);
        canvas.fill_color(0, 0, 0x01020304, 1, 1);
        assert_eq!(canvas.pixels[0], 0x01020304);
    }
}
