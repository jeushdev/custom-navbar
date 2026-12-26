//! The pixel art around the dock or the Start panel: it grows, and snow, fireflies or petals move through it.
use crate::graphics::{paint, Graphics, Place};
use crate::input::animates;
use crate::scene::{DockEdge, Scene, SceneKind};
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::UI::Composition::*;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

const GROW_TIME: f64 = 1.8;
const GROW_STEP: u32 = 33;
const PARTICLE_STEP: u32 = 80;

pub struct Scenery {
    graphics: Graphics,
    pub visual: SpriteVisual,
    picture: Option<CompositionDrawingSurface>,
    scene: Option<Scene>,
    cell: i32,
    growth: f64, // From 0 for nothing to 1 for all of it.
    pub is_off: bool, // Then there is nothing around it at all.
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
            graphics: graphics.clone(), visual: graphics.compositor.CreateSpriteVisual()?, picture: None, scene: None, is_off: false, bounds: RECT::default(), cell: 1,
            growth: 0.0, is_calm: false, is_moving: false, last_step: now, last_particle_step: now, window, timer,
        })
    }

    pub fn growth(&self) -> f64 {
        self.growth
    }

    /// Makes new scenery for something at this place in the window, in pixels.
    pub fn surround(&mut self, place: RECT, kind: SceneKind, edge: DockEdge, scale: f32) -> Result<()> {
        if self.is_off {
            self.bounds = place;
            return self.clear();
        }
        self.cell = (3.0 * scale).round() as i32;
        let art = |pixels: i32| (pixels as f32 / self.cell as f32).round() as i32;
        let scene = Scene::new(kind, edge, art(place.right - place.left), art(place.bottom - place.top));
        let (left, top) = (place.left - scene.dock_x * self.cell, place.top - scene.dock_y * self.cell);
        let (width, height) = (scene.width() * self.cell, scene.height() * self.cell);
        self.bounds = RECT { left, top, right: left + width, bottom: top + height };
        self.visual.SetOffset(Vector3 { X: left as f32, Y: top as f32, Z: 0.0 })?;
        self.visual.SetSize(Vector2 { X: width as f32, Y: height as f32 })?;
        let picture = self.graphics.surface(scene.width() as f32, scene.height() as f32)?;
        let brush = self.graphics.compositor.CreateSurfaceBrushWithSurface(&picture)?;
        brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        self.visual.SetBrush(&brush)?;
        (self.picture, self.scene) = (Some(picture), Some(scene));
        self.draw(false)
    }

    /// Where all of it is in the window.
    pub fn place(&self) -> RECT {
        self.bounds
    }

    fn draw(&mut self, move_particles: bool) -> Result<()> {
        let (Some(scene), Some(picture)) = (&mut self.scene, &self.picture) else { return Ok(()) };
        let (width, height) = (scene.width(), scene.height());
        let pixels = scene.draw(self.growth, !self.is_calm, move_particles);
        paint(picture, |pen| pen.picture(pixels, width, height, Place { x: 0.0, y: 0.0, width: width as f32, height: height as f32 }, true))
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
        unsafe {
            if self.is_moving && !self.is_off && (self.growth < 1.0 || !self.is_calm) && animates() {
                self.last_step = Instant::now();
                SetTimer(self.window, self.timer, if self.growth < 1.0 { GROW_STEP } else { PARTICLE_STEP }, None);
            } else {
                let _ = KillTimer(self.window, self.timer);
            }
        }
    }

    pub fn step(&mut self) -> Result<()> {
        const FIRST_SEEN: f64 = 0.1; // Before this there is hardly anything to see.
        let now = Instant::now();
        let was_growing = self.growth < 1.0;
        self.growth = (self.growth + (now - self.last_step).as_secs_f64() / GROW_TIME).clamp(FIRST_SEEN, 1.0);
        self.last_step = now;
        let moves = now - self.last_particle_step >= Duration::from_millis(PARTICLE_STEP as u64 * 9 / 10);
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
        self.visual.SetBrush(None)
    }
}
