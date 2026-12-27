//! Scenes that people made: which one the dock wears, and changing them.
use super::*;
use crate::maker::{Deed, Page};
use crate::scene_files as files;

/// The one that was chosen. A file that is gone or broken is no reason to stop: then the dock wears one of its own scenes.
pub(super) fn in_use(settings: &Settings, settings_file: &Path) -> Option<Arc<Design>> {
    let id = settings.own_scene.as_ref()?;
    files::load(&files::folder(settings_file), id).ok().map(Arc::new)
}

impl Dock {
    /// What the dock and all that belongs to it are dressed in.
    pub(super) fn theme(&self) -> Theme {
        self.own_scene.clone().map_or(self.settings.scene.into(), Theme::Own)
    }

    pub(super) fn scenes_folder(&self) -> PathBuf {
        files::folder(&self.settings_file)
    }

    pub(super) fn leave_own_scene(&mut self) {
        (self.settings.own_scene, self.own_scene) = (None, None);
    }

    pub(super) fn use_scene(&mut self, kind: SceneKind) -> Result<()> {
        self.settings.scene = kind;
        self.leave_own_scene();
        self.save();
        self.show_theme(true)
    }

    pub(super) fn use_own_scene(&mut self, id: &str) -> Result<()> {
        let Ok(design) = files::load(&self.scenes_folder(), id) else { return Ok(()) };
        self.wear(id.into(), design);
        self.show_theme(true)
    }

    fn wear(&mut self, id: String, design: Design) {
        (self.settings.own_scene, self.own_scene) = (Some(id), Some(Arc::new(design)));
        self.settings.look.no_scenery = false;
        self.save();
    }

    /// Keeps a changed scene in its file and shows it everywhere at once. Returns whether it could be kept.
    pub(super) fn change_design(&mut self, id: String, design: Design) -> Result<bool> {
        let is_kept = files::save(&self.scenes_folder(), &id, &design).is_ok(); // A full disk is no reason to stop.
        self.wear(id, design);
        self.show_theme(false)?;
        Ok(is_kept)
    }

    /// Opens the scene maker, for a new scene or for the one in use.
    pub(super) fn open_maker(&mut self, is_new: bool) -> Result<()> {
        self.customize.close()?;
        let (theme, own) = (self.theme(), files::list(&self.scenes_folder()));
        self.maker.open(&theme, own, rect(self.area), self.screen_scale)?;
        if let (Some(id), Theme::Own(design), false, Some(maker)) =
            (self.settings.own_scene.clone(), &theme, is_new, self.maker.maker())
        {
            maker.go_on(id, Design::clone(design));
            maker.page = Page::Colors;
        }
        if self.test.is_none() {
            input::take_focus(self.maker.window());
        }
        self.maker.refresh()
    }

    pub(super) fn handle_maker(&mut self, message: u32, w: WPARAM, at: (i32, i32)) -> Option<Result<()>> {
        if message == WM_MOUSEMOVE {
            self.watch_for_leaving(self.maker.window());
        }
        let deeds = self.maker.handle(message, w, at)?;
        Some(deeds.and_then(|deeds| deeds.into_iter().try_for_each(|deed| self.do_deed(deed))))
    }

    fn do_deed(&mut self, deed: Deed) -> Result<()> {
        let folder = self.scenes_folder();
        let Some(maker) = self.maker.maker() else { return Ok(()) };
        match deed {
            Deed::Close => return self.maker.close(),
            Deed::ShowFile(id) => {
                let file = files::path(&folder, &id).map(|file| file.to_string_lossy().into_owned());
                return file.map_or(Ok(()), |file| self.act(Action::ShowInFolder(file)));
            }
            Deed::Wear(id) => {
                let design = maker.design.clone();
                self.wear(id, design);
                self.show_theme(true)?;
            }
            Deed::Save | Deed::New => {
                let design = maker.design.clone();
                let id = maker.id.get_or_insert_with(|| files::new_id(&folder, &design.name)).clone();
                if !self.change_design(id, design)? {
                    if let Some(maker) = self.maker.maker() {
                        maker.message = "This scene could not be saved. Is the disk full?".into();
                    }
                }
                if deed == Deed::New {
                    self.scenery.regrow()?;
                }
            }
            Deed::Delete(id) => {
                files::delete(&folder, &id);
                self.leave_own_scene();
                self.save();
                self.show_theme(true)?;
                self.maker.open(&self.theme(), vec![], rect(self.area), self.screen_scale)?;
            }
            Deed::Copy(_) | Deed::Paste => (), // The window has done that.
        }
        if let Some(maker) = self.maker.maker() {
            maker.own = files::list(&folder);
        }
        self.maker.refresh()
    }

    fn show_theme(&mut self, grows: bool) -> Result<()> {
        self.show_glass()?;
        let is_off = self.settings.look.no_scenery;
        (self.scenery.is_off, self.panel.scenery.is_off) = (is_off, is_off);
        self.arrange_bar()?;
        self.put_in_place(None)?;
        if grows {
            self.scenery.regrow()?;
        }
        widgets::set_look(self.theme(), !is_off, grows)
    }
}
