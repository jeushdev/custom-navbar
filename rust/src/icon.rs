//! Loads icons as pixels, with colors already faded by their transparency, which is how Windows draws them.
use windows::core::{Result, HSTRING};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY};
use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, HICON, ICONINFO};

const SIZE_TO_LOAD: i32 = 96;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icon {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

impl Icon {
    /// A smaller copy with these sides at most, where each pixel is the average of the ones it covers.
    pub fn shrunk(&self, side: i32) -> Icon {
        let large = self.width.max(self.height);
        if large <= side {
            return self.clone();
        }
        let (width, height) = ((self.width * side / large).max(1), (self.height * side / large).max(1));
        let mut pixels = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                let (left, right) =
                    (x as f32 * self.width as f32 / width as f32, (x + 1) as f32 * self.width as f32 / width as f32);
                let (top, bottom) = (
                    y as f32 * self.height as f32 / height as f32,
                    (y + 1) as f32 * self.height as f32 / height as f32,
                );
                let (mut sums, mut area) = ([0.0f32; 4], 0.0);
                for from_y in top as i32..(bottom.ceil() as i32).min(self.height) {
                    for from_x in left as i32..(right.ceil() as i32).min(self.width) {
                        let covers = (right.min(from_x as f32 + 1.0) - left.max(from_x as f32))
                            * (bottom.min(from_y as f32 + 1.0) - top.max(from_y as f32));
                        let parts = self.pixels[(from_y * self.width + from_x) as usize].to_be_bytes();
                        for (sum, part) in sums.iter_mut().zip(parts) {
                            *sum += part as f32 * covers;
                        }
                        area += covers;
                    }
                }
                pixels.push(u32::from_be_bytes(sums.map(|sum| (sum / area).round() as u8)));
            }
        }
        Icon { width, height, pixels }
    }
}

/// The full-size icon Windows shows for an app or file.
pub fn of_file(path: &str) -> Result<Icon> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let bitmap = item.GetImage(SIZE { cx: SIZE_TO_LOAD, cy: SIZE_TO_LOAD }, SIIGBF_ICONONLY)?;
        let icon = read(bitmap).map(from_shell);
        let _ = DeleteObject(bitmap);
        icon.ok_or_else(windows::core::Error::from_win32)
    }
}

/// Copies an icon that belongs to another program. None if that program just destroyed it.
pub fn copy(handle: HICON) -> Option<Icon> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(handle, &mut info).ok()?;
        let color = (!info.hbmColor.is_invalid()).then(|| read(info.hbmColor)).flatten();
        let mask = read(info.hbmMask);
        let _ = (DeleteObject(info.hbmColor), DeleteObject(info.hbmMask));
        let (mut icon, mask) = (color?, mask?);
        if icon.pixels.iter().all(|pixel| pixel >> 24 == 0) {
            // An old icon without transparency of its own. Its mask is black where it shows.
            for (pixel, mask) in icon.pixels.iter_mut().zip(mask.pixels) {
                *pixel = if mask & 0xFFFFFF == 0 { *pixel | 0xFF000000 } else { 0 };
            }
        }
        icon.pixels.iter_mut().for_each(fade);
        Some(icon)
    }
}

/// Most apps store edge pixels at full brightness. Showing those as if already faded leaves a bright outline.
fn from_shell(mut icon: Icon) -> Icon {
    let full_brightness = icon.pixels.iter().any(|p| (p >> 16 & 255).max(p >> 8 & 255).max(p & 255) > p >> 24);
    if full_brightness {
        icon.pixels.iter_mut().for_each(fade);
    }
    icon
}

fn fade(pixel: &mut u32) {
    let alpha = *pixel >> 24;
    let part = |shift: u32| (((*pixel >> shift & 255) * alpha + 127) / 255) << shift;
    *pixel = alpha << 24 | part(16) | part(8) | part(0);
}

unsafe fn read(bitmap: HBITMAP) -> Option<Icon> {
    let mut info = BITMAP::default();
    if GetObjectW(bitmap, size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as _)) == 0 {
        return None;
    }
    let (width, height) = (info.bmWidth, info.bmHeight);
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        biHeight: -height,
        biPlanes: 1,
        biBitCount: 32,
        ..Default::default()
    };
    let mut format = BITMAPINFO { bmiHeader: header, ..Default::default() };
    let mut pixels = vec![0u32; (width * height) as usize];
    let screen = GetDC(None);
    let lines =
        GetDIBits(screen, bitmap, 0, height as u32, Some(pixels.as_mut_ptr() as _), &mut format, DIB_RGB_COLORS);
    ReleaseDC(None, screen);
    (lines == height).then_some(Icon { width, height, pixels })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fades_colors_only_where_the_app_did_not() {
        let icon = |pixel| Icon { width: 1, height: 1, pixels: vec![pixel] };
        assert_eq!(from_shell(icon(0x80FFFFFF)).pixels, [0x80808080]);
        assert_eq!(from_shell(icon(0x80808080)).pixels, [0x80808080]);
    }
}
