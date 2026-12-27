//! Scenes that people made: which one the dock wears, and changing them.
use super::*;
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

    /// Keeps a change of the scene in use, and shows it everywhere at once.
    pub(super) fn change_design(&mut self, design: Design) -> Result<()> {
        let Some(id) = self.settings.own_scene.clone().filter(|_| self.own_scene.is_some()) else {
            return self.add_design(design);
        };
        let _ = files::save(&self.scenes_folder(), &id, &design); // A full disk is no reason to stop.
        self.wear(id, design);
        self.show_theme(false)
    }

    /// A new scene, which the dock puts on. The one it wore before stays as it was.
    pub(super) fn add_design(&mut self, design: Design) -> Result<()> {
        let folder = self.scenes_folder();
        let id = files::new_id(&folder, &design.name);
        let _ = files::save(&folder, &id, &design);
        self.wear(id, design);
        self.show_theme(true)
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
