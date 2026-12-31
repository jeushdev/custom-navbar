//! The pixel art around the dock or the Start panel: it grows, and snow, fireflies or petals move through it.
use crate::beat;
use crate::design::Theme;
use crate::graphics::{color, Graphics, PixelArt};
use crate::input::animates;
use crate::scene::{DockEdge, Scene};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Win32::Foundation::{HWND, RECT};
use windows::UI::Composition::*;

const GROW_TIME: f64 = 1.8;
const GROW_STEP: u32 = 33;
const PARTICLE_STEP: u32 = 80;

/// A pixel of the snow, or of a firefly or petal. Windows only has to move it, which costs far less than a new picture.
struct Dot {
    visual: SpriteVisual,
    shown: Option<(i32, i32, u32)>,
}

pub struct Scenery {
    graphics: Graphics,
    pub visual: SpriteVisual,
    dots: Vec<Dot>,
    picture: Option<PixelArt>,
    scene: Option<Scene>,
    cell: i32,
    drawn_growth: Option<f64>, // Of the picture.
    growth: f64,               // From 0 for nothing to 1 for all of it.
    pub is_off: bool,          // Then there is nothing around it at all.
    bounds: RECT,
    pub is_calm: bool,
    is_moving: bool,
    last_step: Instant,
    last_particle_step: Instant,
    window: HWND,
    timer: usize,
}

impl Scenery {
    /// The window gets the timer's messages, and has to call step for each.
    pub fn new(graphics: &Graphics, window: HWND, timer: usize) -> Result<Self> {
        let now = Instant::now();
        Ok(Scenery {
            graphics: graphics.clone(),
            visual: graphics.compositor.CreateSpriteVisual()?,
            dots: vec![],
            picture: None,
            scene: None,
            is_off: false,
            bounds: RECT::default(),
            cell: 1,
            drawn_growth: None,
            growth: 0.0,
            is_calm: false,
            is_moving: false,
            last_step: now,
            last_particle_step: now,
            window,
            timer,
        })
    }

    pub fn growth(&self) -> f64 {
        self.growth
    }

    /// Makes new scenery for something at this place in the window, in pixels.
    pub fn surround(&mut self, place: RECT, theme: &Theme, edge: DockEdge, scale: f32) -> Result<()> {
        if self.is_off {
            self.bounds = place;
            return self.clear();
        }
        self.place_dots(&[])?; // They may get another size.
        self.cell = (3.0 * scale).round() as i32;
        let art = |pixels: i32| (pixels as f32 / self.cell as f32).round() as i32;
        let scene = Scene::new(theme.clone(), edge, art(place.right - place.left), art(place.bottom - place.top));
        let (left, top) = (place.left - scene.dock_x * self.cell, place.top - scene.dock_y * self.cell);
        let (width, height) = (scene.width() * self.cell, scene.height() * self.cell);
        self.bounds = RECT { left, top, right: left + width, bottom: top + height };
        self.visual.SetOffset(Vector3 { X: left as f32, Y: top as f32, Z: 0.0 })?;
        self.visual.SetSize(Vector2 { X: width as f32, Y: height as f32 })?;
        let picture = PixelArt::new(&self.graphics, scene.width(), scene.height())?;
        let brush = self.graphics.compositor.CreateSurfaceBrushWithSurface(&picture.surface)?;
        brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        self.visual.SetBrush(&brush)?;
        (self.picture, self.scene, self.drawn_growth) = (Some(picture), Some(scene), None);
        self.draw(false)
    }

    /// Where all of it is in the window.
    pub fn place(&self) -> RECT {
        self.bounds
    }

    fn draw(&mut self, move_particles: bool) -> Result<()> {
        if self.growth < 1.0 && !animates() {
            self.growth = 1.0; // Without animations nothing would make it grow.
        }
        let (Some(scene), Some(picture)) = (&mut self.scene, &mut self.picture) else { return Ok(()) };
        if self.drawn_growth != Some(self.growth) {
            picture.show(scene.still(self.growth))?;
            self.drawn_growth = Some(self.growth);
        }
        let dots = scene.particles(!self.is_calm, move_particles);
        self.place_dots(&dots)
    }

    fn place_dots(&mut self, wanted: &[(i32, i32, u32)]) -> Result<()> {
        while self.dots.len() < wanted.len() {
            let visual = self.graphics.compositor.CreateSpriteVisual()?;
            visual.SetIsVisible(false)?;
            self.visual.Children()?.InsertAtTop(&visual)?;
            self.dots.push(Dot { visual, shown: None });
        }
        let cell = self.cell as f32;
        for (i, dot) in self.dots.iter_mut().enumerate() {
            let (wanted, shown) = (wanted.get(i).copied(), dot.shown);
            if wanted == shown {
                continue;
            }
            dot.shown = wanted;
            let Some((x, y, argb)) = wanted else {
                dot.visual.SetIsVisible(false)?;
                continue;
            };
            dot.visual.SetOffset(Vector3 { X: x as f32 * cell, Y: y as f32 * cell, Z: 0.0 })?;
            if shown.is_none_or(|shown| shown.2 != argb) {
                dot.visual.SetSize(Vector2 { X: cell, Y: cell })?;
                dot.visual.SetBrush(&self.graphics.compositor.CreateColorBrushWithColor(color(argb))?)?;
            }
            if shown.is_none() {
                dot.visual.SetIsVisible(true)?;
            }
        }
        Ok(())
    }

    pub fn grow_from(&mut self, growth: f64) -> Result<()> {
        self.growth = if animates() && !self.is_off { growth } else { 1.0 };
        self.draw(false)?;
        self.update_timer();
        Ok(())
    }

    /// Starts over from nothing, unless this is over an app: then all of it is there at once.
    pub fn regrow(&mut self) -> Result<()> {
        self.grow_from(if self.is_calm { 1.0 } else { 0.0 })
    }

    /// Lets it grow and move. It waits while things slide, to keep the slide smooth.
    pub fn set_moving(&mut self, moving: bool) {
        self.is_moving = moving;
        self.update_timer();
    }

    /// Without snow, fireflies or petals nothing moves in front of an app. Scenery that is still growing does finish.
    pub fn set_calm(&mut self, calm: bool) -> Result<()> {
        if calm != std::mem::replace(&mut self.is_calm, calm) {
            self.draw(false)?;
            self.update_timer();
        }
        Ok(())
    }

    fn update_timer(&mut self) {
        let moves = self.is_moving && !self.is_off && (self.growth < 1.0 || !self.is_calm) && animates();
        if moves {
            self.last_step = Instant::now();
        }
        beat::set(
            self.window,
            self.timer,
            if !moves {
                0
            } else if self.growth < 1.0 {
                GROW_STEP
            } else {
                PARTICLE_STEP
            },
        );
    }

    pub fn step(&mut self) -> Result<()> {
        const FIRST_SEEN: f64 = 0.1; // Before this there is hardly anything to see.
        let now = Instant::now();
        let was_growing = self.growth < 1.0;
        self.growth = (self.growth + (now - self.last_step).as_secs_f64() / GROW_TIME).clamp(FIRST_SEEN, 1.0);
        self.last_step = now;
        let moves =
            !was_growing || now - self.last_particle_step >= Duration::from_millis(PARTICLE_STEP as u64 * 9 / 10);
        if moves {
            self.last_particle_step = now;
        }
        self.draw(moves)?;
        if was_growing && self.growth >= 1.0 {
            self.update_timer();
        }
        Ok(())
    }

    /// Frees the pictures until it surrounds something again.
    pub fn clear(&mut self) -> Result<()> {
        (self.picture, self.scene) = (None, None);
        self.place_dots(&[])?;
        self.visual.SetBrush(None)
    }
}
