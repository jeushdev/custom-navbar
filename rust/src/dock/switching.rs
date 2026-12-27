//! How the dock runs the window switcher that Alt+Tab opens.
use super::*;

impl Dock {
    pub(super) fn switch_step(&mut self, by: isize) -> Result<()> {
        let (front, apps) = (self.front(), &self.facts.apps);
        let is_test = self.test.is_some();
        self.switcher.go(by, front, |windows| {
            windows
                .iter()
                .filter_map(|window| {
                    let title = window.title();
                    if title.is_empty() || (is_test && !Test::is_sample(*window)) {
                        return None;
                    }
                    let known = apps.iter().find(|app| app.windows.iter().any(|open| open.window == *window));
                    let icon = known.and_then(|app| app.icon.clone()).or_else(|| window.icon().map(Arc::new));
                    Some(Sign::new(*window, title, icon))
                })
                .collect()
        });
        if self.switcher.is_moving() {
            self.keep_moving();
        }
        Ok(())
    }

    pub(super) fn switch_finish(&mut self, go: bool) -> Result<()> {
        let Some(window) = self.switcher.finish()?.filter(|_| go) else { return Ok(()) };
        match &self.test {
            Some(test) => test.log(&format!("Switch({:?})", window.title())),
            None => switcher::go_to(window),
        }
        Ok(())
    }

    pub(super) fn handle_switcher(&mut self, message: u32, used: usize, at: (i32, i32)) -> Option<Result<()>> {
        match message {
            WM_MOUSEMOVE => self.switcher.mouse_moved(at),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                let go = self.switcher.click(at);
                return Some(self.switch_finish(go));
            }
            readable::USE => {
                let go = self.switcher.take(used);
                return Some(self.switch_finish(go));
            }
            _ => return None,
        }
        if self.switcher.is_moving() {
            self.keep_moving();
        }
        Some(Ok(()))
    }
}
