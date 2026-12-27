//! The list of background apps, which opens beside the dock.
use super::*;

impl Dock {
    pub(super) fn toggle_tray_list(&mut self) -> Result<()> {
        if self.tray_list.is_open {
            self.tray_list.hide();
            return Ok(());
        }
        if self.test.is_none() {
            self.dismiss_panel(false);
            self.dismiss_status_panel(false);
            let _ = unsafe { SetForegroundWindow(self.input) }; // Without focus, the list would not notice a click elsewhere.
            self.had_focus = Window::foreground().process() == std::process::id();
        }
        self.tip.hide();
        self.show_tray_list()
    }

    /// A tray icon's cell, in pixels inside the list.
    pub(super) fn tray_cell(&self, i: usize) -> Place {
        let at = |i: usize| ((TRAY_PADDING + i as f32 * TRAY_CELL) * self.scale).round();
        let (column, row) = (i % TRAY_COLUMNS, i / TRAY_COLUMNS);
        Place { x: at(column), y: at(row), width: at(column + 1) - at(column), height: at(row + 1) - at(row) }
    }

    pub(super) fn show_tray_list(&mut self) -> Result<()> {
        self.tray_icons = self.tray.visible();
        let icons = &self.tray_icons;
        if icons.is_empty() {
            self.tray_list.hide();
            return Ok(());
        }
        let scale = self.scale;
        let (columns, rows) = (icons.len().min(TRAY_COLUMNS), icons.len().div_ceil(TRAY_COLUMNS));
        let size = |cells: usize| ((cells as f32 * TRAY_CELL + 2.0 * TRAY_PADDING) * scale).round() as i32;
        let (Some(button), dock) = (self.on_screen(Part::Tray), self.place()) else { return Ok(()) };
        let place = self.beside(self.settings.edge, button, dock, (size(columns), size(rows)), 8.0);
        let cells: Vec<Place> = (0..icons.len()).map(|i| self.tray_cell(i)).collect();
        let hovered = self.hovered;
        self.tray_list.show(place, |pen, whole| {
            pen.fill(whole, 12.0 * scale, BACK)?;
            pen.outline(whole, 12.0 * scale, scale.round().max(1.0), 0x5CFFFFFF)?;
            for (i, (icon, cell)) in icons.iter().zip(cells).enumerate() {
                if hovered == Some(Hovered::TrayIcon(i)) {
                    pen.fill(cell, 8.0 * scale, HOVERED)?;
                }
                let side = (TRAY_ICON * scale).round();
                let at = Place {
                    x: cell.x + ((cell.width - side) / 2.0).round(),
                    y: cell.y + ((cell.height - side) / 2.0).round(),
                    width: side,
                    height: side,
                };
                if let Some(image) = &icon.image {
                    pen.icon(image, at)?;
                }
            }
            Ok(())
        })
    }

    pub(super) fn handle_tray_list(&mut self, message: u32, used: usize, (x, y): (i32, i32)) -> Option<Result<()>> {
        let over = (0..self.tray_icons.len()).find(|i| self.tray_cell(*i).contains(x as f32, y as f32));
        Some(match message {
            WM_MOUSEMOVE => {
                self.watch_for_leaving(self.tray_list.window);
                self.hover(over.map(Hovered::TrayIcon))
            }
            WM_MOUSELEAVE => self.hover(None),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONUP => {
                if let Some(i) = over {
                    self.click_tray_icon(i, message == WM_RBUTTONUP, message == WM_LBUTTONDBLCLK);
                }
                Ok(())
            }
            readable::USE => {
                self.click_tray_icon(used, false, false);
                Ok(())
            }
            _ => return None,
        })
    }

    fn click_tray_icon(&mut self, i: usize, is_right: bool, is_double: bool) {
        if let (Some(place), Some(icon)) = (self.hovered_place(Hovered::TrayIcon(i)), self.tray_icons.get(i)) {
            self.tip.hide();
            icon.click(is_right, is_double, (middle(place).0, place.top));
        }
    }
}
