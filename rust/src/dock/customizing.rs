//! What the Customize window and the first setup change on the dock.
use super::*;
use crate::scene_files as files;

impl Dock {
    /// Starts with the apps that someone new already has, and lets them choose the rest.
    pub(super) fn welcome(&mut self) -> Result<()> {
        let Some(found) = self.looking.take().and_then(|looking| looking.try_recv().ok()) else { return Ok(()) };
        self.settings.pinned = found.iter().map(|app| app.key.clone()).collect();
        self.found_apps = found;
        self.save(); // From now on, they aren't new.
        self.watch.ask(Ask::Pinned(self.settings.pinned.clone()));
        self.open_customize(true)
    }

    pub(super) fn customize_pages(&self, is_setup: bool) -> Vec<customize::Page> {
        let extras = customize::Extras {
            starts_with_windows: self.installed.as_ref().map(Places::starts_with_windows),
            reads_claude: self.installed.as_ref().and_then(Places::claude).map(|connection| connection.is_on()),
        };
        if is_setup {
            customize::setup_pages(&self.settings, extras, &self.found_apps, self.answered_taskbar)
        } else {
            let own = files::list(&self.scenes_folder());
            let in_use = self.settings.own_scene.as_deref().filter(|_| self.own_scene.is_some());
            customize::pages(&self.settings, extras, customize::OwnScenes { all: &own, in_use })
        }
    }

    pub(super) fn open_customize(&mut self, is_setup: bool) -> Result<()> {
        self.maker.close()?;
        self.customize.open(self.customize_pages(is_setup), is_setup, rect(self.area), self.screen_scale)?;
        if self.test.is_none() {
            input::take_focus(self.customize.window());
        }
        Ok(())
    }

    pub(super) fn change_look(&mut self, change: Change) -> Result<()> {
        if let (Change::Tint(tint), Some(design), Some(id)) = (change, &self.own_scene, self.settings.own_scene.clone())
        {
            let mut design = Design::clone(design);
            design.glass = tint;
            return self.change_design(id, design).map(|_| ());
        }
        let is_known = self.settings.look.change(change);
        match change {
            Change::Edge(edge) if edge != self.settings.edge => {
                self.move_to_edge(edge)?;
                self.keep_moving();
            }
            Change::Edge(_) => return Ok(()),
            Change::Scenery(Some(kind)) => {
                self.settings.scene = kind;
                self.leave_own_scene();
            }
            Change::Original => {
                self.settings.scene = SceneKind::Snow;
                self.leave_own_scene();
                (self.settings.big_status_bar, self.settings.status_bar_spot) = (false, BarSpot::BottomRight);
                widgets::set_size(Size::Normal)?;
                if self.settings.edge != DockEdge::Bottom {
                    self.move_to_edge(DockEdge::Bottom)?;
                    self.keep_moving();
                }
            }
            _ => debug_assert!(is_known),
        }
        self.save();
        if let Change::Edge(_) = change {
            return Ok(());
        }
        self.show_glass()?;
        let look = &self.settings.look;
        (self.scenery.is_off, self.panel.scenery.is_off) = (look.no_scenery, look.no_scenery);
        let from = middle(self.place());
        self.arrange_bar()?;
        self.draw_dock()?;
        if let Change::Along(_) = change {
            self.put_in_place(Some(from))?; // It glides over.
            self.keep_moving();
        } else {
            self.put_in_place(None)?;
        }
        if matches!(change, Change::Scenery(_) | Change::Original) {
            self.scenery.regrow()?;
        }
        widgets::set_look(self.theme(), !self.settings.look.no_scenery, true)
    }

    /// Takes over the glass that was chosen, or that comes with the scene.
    pub(super) fn show_glass(&mut self) -> Result<()> {
        let style = self.settings.look.in_theme(&self.theme()).style();
        if self.view.graphics().style() == style {
            return Ok(());
        }
        self.view.graphics().set_style(style);
        if self.customize.is_open {
            self.customize.refresh_glass()?;
        }
        self.maker.refresh_glass()
    }

    pub(super) fn handle_customize(&mut self, message: u32, w: WPARAM, (x, y): (i32, i32)) -> Option<Result<()>> {
        if !self.customize.is_open {
            return None;
        }
        let wish = match message {
            WM_MOUSEMOVE => {
                self.watch_for_leaving(self.customize.window());
                self.customize.hover(Some((x, y))).map(|_| None)
            }
            WM_MOUSELEAVE => self.customize.hover(None).map(|_| None),
            WM_LBUTTONDOWN => self.customize.press(x, y),
            WM_KEYDOWN => self.customize.key(VIRTUAL_KEY(w.0 as u16), unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0),
            readable::USE => self.customize.choose(w.0),
            WM_CLOSE => Ok(Some(customize::Wish::Close)),
            _ => return None,
        };
        Some(wish.and_then(|wish| match wish {
            Some(customize::Wish::Act(action)) => self.act(action),
            Some(customize::Wish::Close) => self.customize.close(),
            None => Ok(()),
        }))
    }
}
