//! Draws text, icons and pixel art into surfaces that Windows' compositor then shows and moves by itself.
use crate::icon::Icon;
use crate::layout::BORDER;
use std::cell::Cell;
use std::rc::Rc;
use windows::core::{h, w, Interface, Result, HSTRING, PCWSTR};
use windows::Foundation::Numerics::{Matrix3x2, Vector2, Vector3};
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::{BOOL, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorInterop};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};
use windows::UI::Color;
use windows::UI::Composition::*;

pub const LIGHT: u32 = 0xFFF2F2F5;
const OUTLINE: u32 = 0x5CFFFFFF;

#[derive(Clone, Copy, PartialEq)]
pub enum Font {
    Text,
    Bold,
    Symbols,
}

/// What the person chose for all glass, in units and 0xAARRGGBB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub tint: u32,
    pub radius: f32,
    pub accent: u32,
}

#[derive(Clone)]
pub struct Graphics {
    style: Rc<Cell<Style>>, // All copies share it.
    pub compositor: Compositor,
    device: CompositionGraphicsDevice,
    for_pixels: (CompositionGraphicsDevice, ID3D11DeviceContext), // Takes plain pixels, without Direct2D in between.
    writer: IDWriteFactory,
    _queue: DispatcherQueueController, // The compositor needs it to stay alive.
}

fn surface_of(device: &CompositionGraphicsDevice, width: f32, height: f32) -> Result<CompositionDrawingSurface> {
    device.CreateDrawingSurface(
        Size { Width: width, Height: height },
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        DirectXAlphaMode::Premultiplied,
    )
}

/// 0xAARRGGBB as the compositor wants it.
pub fn color(argb: u32) -> Color {
    let [a, r, g, b] = argb.to_be_bytes();
    Color { A: a, R: r, G: g, B: b }
}

impl Graphics {
    /// Needs a thread that keeps handling its messages.
    pub fn new(style: Style) -> Result<Self> {
        unsafe {
            let queue = CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            })?;
            let compositor = Compositor::new()?;
            let (mut device, mut context) = (None, None);
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT
                | D3D11_CREATE_DEVICE_SINGLETHREADED
                | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
            // Windows' own software drawing is as fast for pictures this small, and does without the driver of the graphics card,
            // which takes more than 20 MB in each program that uses it. The compositor still uses the graphics card.
            let mut create = |kind| {
                D3D11CreateDevice(
                    None,
                    kind,
                    None,
                    flags,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
            };
            create(D3D_DRIVER_TYPE_WARP).or_else(|_| create(D3D_DRIVER_TYPE_HARDWARE))?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let device: IDXGIDevice = device.expect("it was just made").cast()?;
            let interop: ICompositorInterop = compositor.cast()?;
            let for_pixels = (interop.CreateGraphicsDevice(&device)?, context.expect("it was just made"));
            let device = interop.CreateGraphicsDevice(&factory.CreateDevice(&device)?)?;
            Ok(Graphics {
                style: Rc::new(Cell::new(style)),
                compositor,
                device,
                for_pixels,
                writer: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                _queue: queue,
            })
        }
    }

    pub fn style(&self) -> Style {
        self.style.get()
    }

    /// Counts for glass that is made from now on.
    pub fn set_style(&self, style: Style) {
        self.style.set(style);
    }

    pub fn surface(&self, width: f32, height: f32) -> Result<CompositionDrawingSurface> {
        surface_of(&self.device, width, height)
    }

    pub fn sprite(&self, parent: &ContainerVisual, brush: &CompositionBrush, place: Place) -> Result<SpriteVisual> {
        let sprite = self.compositor.CreateSpriteVisual()?;
        sprite.SetBrush(brush)?;
        sprite.SetOffset(Vector3 { X: place.x, Y: place.y, Z: 0.0 })?;
        sprite.SetSize(Vector2 { X: place.width, Y: place.height })?;
        parent.Children()?.InsertAtTop(&sprite)?;
        Ok(sprite)
    }

    /// Blurred, tinted glass with a light edge.
    pub fn glass(&self, width: f32, height: f32, scale: f32) -> Result<ContainerVisual> {
        self.glass_with_corners(width, height, scale, self.style().radius)
    }

    pub fn glass_with_corners(&self, width: f32, height: f32, scale: f32, radius: f32) -> Result<ContainerVisual> {
        let compositor = &self.compositor;
        let tint = self.style().tint;
        let size = Vector2 { X: width, Y: height };
        let shape = |inset: f32| -> Result<CompositionRoundedRectangleGeometry> {
            let shape = compositor.CreateRoundedRectangleGeometry()?;
            shape.SetOffset(Vector2 { X: inset, Y: inset })?;
            shape.SetSize(Vector2 { X: width - 2.0 * inset, Y: height - 2.0 * inset })?;
            shape.SetCornerRadius(Vector2 {
                X: (radius * scale - inset).max(0.0),
                Y: (radius * scale - inset).max(0.0),
            })?;
            Ok(shape)
        };
        let whole = Place { x: 0.0, y: 0.0, width, height };
        let back = compositor.CreateContainerVisual()?;
        back.SetSize(size)?;
        back.SetClip(&compositor.CreateGeometricClipWithGeometry(&shape(0.0)?)?)?;
        self.sprite(&back, &compositor.CreateHostBackdropBrush()?.cast()?, whole)?;
        self.sprite(&back, &compositor.CreateColorBrushWithColor(color(tint))?.cast()?, whole)?;

        let line = compositor.CreateSpriteShapeWithGeometry(&shape(BORDER * scale / 2.0)?)?;
        line.SetStrokeBrush(&compositor.CreateColorBrushWithColor(color(OUTLINE))?)?;
        line.SetStrokeThickness(BORDER * scale)?;
        let edge = compositor.CreateShapeVisual()?;
        edge.SetSize(size)?;
        edge.Shapes()?.Append(&line)?;

        let glass = compositor.CreateContainerVisual()?;
        glass.SetSize(size)?;
        glass.Children()?.InsertAtTop(&back)?;
        glass.Children()?.InsertAtTop(&edge)?;
        Ok(glass)
    }

    fn format(&self, font: Font, size: f32) -> Result<IDWriteTextFormat> {
        unsafe {
            let family = if font == Font::Symbols { w!("Segoe Fluent Icons") } else { w!("Segoe UI Variable Text") };
            let weight = if font == Font::Bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
            let format = self.writer.CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                PCWSTR(h!("").as_ptr()),
            )?;
            let dots = self.writer.CreateEllipsisTrimmingSign(&format)?;
            format.SetTrimming(
                &DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() },
                &dots,
            )?;
            Ok(format)
        }
    }

    /// The text laid out on one line, cut off with dots at the widest it may be.
    pub fn text(&self, text: &str, font: Font, size: f32, widest: f32) -> Result<Text> {
        unsafe {
            let format = self.format(font, size)?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let layout = self.writer.CreateTextLayout(HSTRING::from(text).as_wide(), &format, widest, 1000.0)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok(Text { layout, width: metrics.widthIncludingTrailingWhitespace.min(widest), height: metrics.height })
        }
    }

    /// The text on as many lines as it needs.
    pub fn wrapped(&self, text: &str, font: Font, size: f32, width: f32) -> Result<Text> {
        unsafe {
            let format = self.format(font, size)?;
            let layout = self.writer.CreateTextLayout(HSTRING::from(text).as_wide(), &format, width, 100_000.0)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok(Text { layout, width, height: metrics.height })
        }
    }

    /// The text on at most two lines, each in the middle of the width.
    pub fn two_lines(&self, text: &str, size: f32, width: f32) -> Result<Text> {
        unsafe {
            let format = self.format(Font::Text, size)?;
            format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            let height = self.text("X", Font::Text, size, width)?.height * 2.2;
            let layout = self.writer.CreateTextLayout(HSTRING::from(text).as_wide(), &format, width, height)?;
            Ok(Text { layout, width, height })
        }
    }
}

pub struct Text {
    layout: IDWriteTextLayout,
    pub width: f32,
    pub height: f32,
}

impl Text {
    /// Sizes in the units of the layout. It is still drawn in pixels.
    pub fn scaled(self, scale: f32) -> Self {
        Text { width: self.width / scale, height: self.height / scale, ..self }
    }

    /// How far from the start the letter at this place in the text begins, in pixels.
    pub fn letter_start(&self, text: &str, letter: usize) -> Result<f32> {
        let at: usize = text.chars().take(letter).map(char::len_utf16).sum();
        let (mut x, mut y, mut metrics) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        unsafe { self.layout.HitTestTextPosition(at as u32, false, &mut x, &mut y, &mut metrics)? };
        Ok(x)
    }

    /// The box around the letter at this place in the text, in pixels.
    pub fn letter_place(&self, text: &str, letter: usize) -> Result<Place> {
        let at: usize = text.chars().take(letter).map(char::len_utf16).sum();
        let (mut x, mut y, mut metrics) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        unsafe { self.layout.HitTestTextPosition(at as u32, false, &mut x, &mut y, &mut metrics)? };
        Ok(Place { x, y, width: metrics.width, height: metrics.height })
    }

    /// The letter whose start is nearest to a point, in pixels.
    pub fn letter_at(&self, text: &str, x: f32, y: f32) -> Result<usize> {
        let (mut after, mut inside, mut metrics) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        unsafe { self.layout.HitTestPoint(x, y, &mut after, &mut inside, &mut metrics)? };
        let at = metrics.textPosition as usize + if after.as_bool() { metrics.length as usize } else { 0 };
        let mut units = 0;
        Ok(text
            .chars()
            .take_while(|letter| {
                units += letter.len_utf16();
                units <= at
            })
            .count())
    }

    /// The start of a letter that is nearest to this many pixels from the start.
    pub fn nearest_letter(&self, text: &str, x: f32) -> Result<usize> {
        let starts =
            (0..=text.chars().count()).map(|letter| self.letter_start(text, letter)).collect::<Result<Vec<f32>>>()?;
        Ok((0..starts.len()).min_by(|a, b| (starts[*a] - x).abs().total_cmp(&(starts[*b] - x).abs())).unwrap_or(0))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Place {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    /// The smallest place around both.
    pub fn with(self, other: Place) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Place {
            x,
            y,
            width: (self.x + self.width).max(other.x + other.width) - x,
            height: (self.y + self.height).max(other.y + other.height) - y,
        }
    }

    pub fn scaled(self, by: f32) -> Self {
        Place { x: self.x * by, y: self.y * by, width: self.width * by, height: self.height * by }
    }
}

/// What can be drawn on a surface.
pub struct Pen(ID2D1DeviceContext);

/// Clears the surface and draws on it.
pub fn paint(surface: &CompositionDrawingSurface, draw: impl FnOnce(&Pen) -> Result<()>) -> Result<()> {
    paint_part(surface, None, draw)
}

/// Clears and draws only this part of the surface, or all of it. Windows then only shows that part again.
pub fn paint_part(
    surface: &CompositionDrawingSurface,
    part: Option<RECT>,
    draw: impl FnOnce(&Pen) -> Result<()>,
) -> Result<()> {
    unsafe {
        let surface: ICompositionDrawingSurfaceInterop = surface.cast()?;
        let mut at = POINT::default();
        let context: ID2D1DeviceContext = surface.BeginDraw(part.as_ref().map(|part| part as *const _), &mut at)?; // It may be a part of a larger picture.
        let (left, top) = part.map_or((0, 0), |part| (part.left, part.top));
        context.SetDpi(96.0, 96.0);
        context.SetTransform(&Matrix3x2::translation((at.x - left) as f32, (at.y - top) as f32));
        context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        if let Some(part) = part {
            // Nothing around this part may change.
            let place = Place {
                x: part.left as f32,
                y: part.top as f32,
                width: (part.right - part.left) as f32,
                height: (part.bottom - part.top) as f32,
            };
            context.PushAxisAlignedClip(&rect(place), D2D1_ANTIALIAS_MODE_ALIASED);
        }
        context.Clear(Some(&D2D1_COLOR_F::default()));
        let pen = Pen(context);
        let drawn = draw(&pen);
        if part.is_some() {
            pen.0.PopAxisAlignedClip();
        }
        surface.EndDraw()?;
        drawn
    }
}

/// Pixel art on the screen. Only the part that differs from the last time is sent there, at once: each time costs about as
/// much as a few thousand pixels.
pub struct PixelArt {
    pub surface: CompositionDrawingSurface,
    context: ID3D11DeviceContext,
    shown: Vec<u32>,
    width: i32,
}

impl PixelArt {
    /// Starts out empty.
    pub fn new(graphics: &Graphics, width: i32, height: i32) -> Result<Self> {
        let (device, context) = &graphics.for_pixels;
        let art = PixelArt {
            surface: surface_of(device, width as f32, height as f32)?,
            context: context.clone(),
            shown: vec![0; (width * height) as usize],
            width,
        };
        art.send(None, RECT { left: 0, top: 0, right: width, bottom: height })?;
        Ok(art)
    }

    /// Shows these pixels, with colors already multiplied by their opacity.
    pub fn show(&mut self, pixels: &[u32]) -> Result<()> {
        self.show_rows(pixels, (0, pixels.len() as i32 / self.width))
    }

    /// The same when only something from the first row up to the last can have changed.
    pub fn show_rows(&mut self, pixels: &[u32], (from, to): (i32, i32)) -> Result<()> {
        assert_eq!(pixels.len(), self.shown.len());
        let rows = (from * self.width) as usize..(to * self.width) as usize;
        let Some(part) = changed_part(&self.shown[rows.clone()], &pixels[rows.clone()], self.width) else {
            return Ok(());
        };
        self.shown[rows.clone()].copy_from_slice(&pixels[rows]);
        let part = RECT { top: part.top + from, bottom: part.bottom + from, ..part };
        self.send(Some(&part), part)
    }

    /// The first time everything has to be sent, without naming a part.
    fn send(&self, named: Option<&RECT>, part: RECT) -> Result<()> {
        unsafe {
            let surface: ICompositionDrawingSurfaceInterop = self.surface.cast()?;
            let mut at = POINT::default();
            let texture: ID3D11Texture2D = surface.BeginDraw(named.map(|part| part as *const _), &mut at)?; // It may be a part of a larger picture.
            let (left, top) = (at.x as u32, at.y as u32);
            let to = D3D11_BOX {
                left,
                top,
                front: 0,
                right: left + (part.right - part.left) as u32,
                bottom: top + (part.bottom - part.top) as u32,
                back: 1,
            };
            let from = &self.shown[(part.top * self.width + part.left) as usize..];
            self.context.UpdateSubresource(&texture, 0, Some(&to), from.as_ptr() as _, self.width as u32 * 4, 0);
            surface.EndDraw()
        }
    }
}

/// The smallest box around all pixels that differ.
fn changed_part(old: &[u32], new: &[u32], width: i32) -> Option<RECT> {
    let mut part: Option<RECT> = None;
    for (y, (old, new)) in (0..).zip(old.chunks(width as usize).zip(new.chunks(width as usize))) {
        let differs = |(a, b): (&u32, &u32)| a != b;
        let Some(left) = old.iter().zip(new).position(differs) else { continue };
        let right = old.iter().zip(new).rposition(differs).unwrap_or(left) as i32 + 1;
        let left = left as i32;
        part = Some(part.map_or(RECT { left, top: y, right, bottom: y + 1 }, |part| RECT {
            left: part.left.min(left),
            right: part.right.max(right),
            bottom: y + 1,
            ..part
        }));
    }
    part
}

impl Pen {
    fn brush(&self, argb: u32) -> Result<ID2D1SolidColorBrush> {
        let [a, r, g, b] = argb.to_be_bytes().map(|part| part as f32 / 255.0);
        unsafe { self.0.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a }, None) }
    }

    pub fn text(&self, text: &Text, x: f32, y: f32, argb: u32) -> Result<()> {
        unsafe {
            self.0.DrawTextLayout(D2D_POINT_2F { x, y }, &text.layout, &self.brush(argb)?, D2D1_DRAW_TEXT_OPTIONS_CLIP)
        };
        Ok(())
    }

    pub fn fill(&self, place: Place, radius: f32, argb: u32) -> Result<()> {
        unsafe {
            self.0.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: rect(place), radiusX: radius, radiusY: radius },
                &self.brush(argb)?,
            )
        };
        Ok(())
    }

    /// Fills a place that has round corners at its bottom only.
    pub fn fill_below(&self, place: Place, radius: f32, argb: u32) -> Result<()> {
        self.inside(place, |pen| {
            pen.fill(Place { y: place.y - 2.0 * radius, height: place.height + 2.0 * radius, ..place }, radius, argb)
        })
    }

    /// Fills a place that has round corners at its left only.
    pub fn fill_left(&self, place: Place, radius: f32, argb: u32) -> Result<()> {
        self.inside(place, |pen| pen.fill(Place { width: place.width + 2.0 * radius, ..place }, radius, argb))
    }

    /// The top left corner of a round box, drawn as a line.
    pub fn corner(&self, place: Place, radius: f32, thick: f32, argb: u32) -> Result<()> {
        self.inside(place, |pen| {
            pen.outline(Place { width: place.width * 3.0, height: place.height * 3.0, ..place }, radius, thick, argb)
        })
    }

    /// Draws only what is inside this place.
    pub fn inside(&self, place: Place, draw: impl FnOnce(&Pen) -> Result<()>) -> Result<()> {
        unsafe { self.0.PushAxisAlignedClip(&rect(place), D2D1_ANTIALIAS_MODE_ALIASED) };
        let done = draw(self);
        unsafe { self.0.PopAxisAlignedClip() };
        done
    }

    /// Draws only what is inside the place.
    pub fn clipped(&self, place: Place, draw: impl FnOnce(&Pen) -> Result<()>) -> Result<()> {
        unsafe { self.0.PushAxisAlignedClip(&rect(place), D2D1_ANTIALIAS_MODE_ALIASED) };
        let done = draw(self);
        unsafe { self.0.PopAxisAlignedClip() };
        done
    }

    /// A line along the inside of the place's border.
    pub fn outline(&self, place: Place, radius: f32, thick: f32, argb: u32) -> Result<()> {
        let half = thick / 2.0;
        let inside =
            Place { x: place.x + half, y: place.y + half, width: place.width - thick, height: place.height - thick };
        let shape = D2D1_ROUNDED_RECT { rect: rect(inside), radiusX: radius - half, radiusY: radius - half };
        unsafe { self.0.DrawRoundedRectangle(&shape, &self.brush(argb)?, thick, None) };
        Ok(())
    }

    pub fn line(&self, from: (f32, f32), to: (f32, f32), thick: f32, argb: u32) -> Result<()> {
        let point = |(x, y)| D2D_POINT_2F { x, y };
        unsafe { self.0.DrawLine(point(from), point(to), &self.brush(argb)?, thick, None) };
        Ok(())
    }

    pub fn circle(&self, (x, y): (f32, f32), radius: f32, argb: u32) -> Result<()> {
        unsafe {
            self.0.FillEllipse(
                &D2D1_ELLIPSE { point: D2D_POINT_2F { x, y }, radiusX: radius, radiusY: radius },
                &self.brush(argb)?,
            )
        };
        Ok(())
    }

    /// Draws everything this many times as large.
    pub fn enlarged(&self, times: f32, draw: impl FnOnce(&Pen) -> Result<()>) -> Result<()> {
        self.changed(Matrix3x2 { M11: times, M22: times, ..Default::default() }, draw)
    }

    /// Draws around this point, turned by an angle in radians.
    pub fn turned(&self, angle: f32, (x, y): (f32, f32), draw: impl FnOnce(&Pen) -> Result<()>) -> Result<()> {
        let (sin, cos) = angle.sin_cos();
        self.changed(Matrix3x2 { M11: cos, M12: sin, M21: -sin, M22: cos, M31: x, M32: y }, draw)
    }

    fn changed(&self, by: Matrix3x2, draw: impl FnOnce(&Pen) -> Result<()>) -> Result<()> {
        let mut before = Matrix3x2::default();
        unsafe {
            self.0.GetTransform(&mut before);
            self.0.SetTransform(&(by * before));
        }
        let done = draw(self);
        unsafe { self.0.SetTransform(&before) };
        done
    }

    pub fn picture(&self, pixels: &[u32], width: i32, height: i32, place: Place, sharp: bool) -> Result<()> {
        assert_eq!(pixels.len(), (width * height) as usize);
        let format = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let quality =
            if sharp { D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR } else { D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
        unsafe {
            let bitmap = self.0.CreateBitmap(
                D2D_SIZE_U { width: width as u32, height: height as u32 },
                Some(pixels.as_ptr() as _),
                width as u32 * 4,
                &format,
            )?;
            self.0.DrawBitmap(&bitmap, Some(&rect(place)), 1.0, quality, None, None);
        }
        Ok(())
    }

    pub fn icon(&self, icon: &Icon, place: Place) -> Result<()> {
        self.picture(&icon.pixels, icon.width, icon.height, place, false)
    }
}

fn rect(place: Place) -> D2D_RECT_F {
    D2D_RECT_F { left: place.x, top: place.y, right: place.x + place.width, bottom: place.y + place.height }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_changed() {
        let old = vec![0; 40]; // Ten wide.
        let mut new = old.clone();
        for at in [12, 25, 37] {
            new[at] = 1;
        }
        assert_eq!(changed_part(&old, &new, 10), Some(RECT { left: 2, top: 1, right: 8, bottom: 4 }));
        assert_eq!(changed_part(&old, &old, 10), None);
    }
}
