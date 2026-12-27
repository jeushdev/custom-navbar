//! The tooltips beside the dock.
use super::*;

impl Dock {
    pub(super) fn hover(&mut self, over: Option<Hovered>) -> Result<()> {
        if over == self.hovered {
            return Ok(());
        }
        let was_over_list = matches!(self.hovered, Some(Hovered::TrayIcon(_)));
        self.hovered = over;
        self.tip.hide();
        unsafe {
            if over.is_some() {
                SetTimer(self.input, TIP_TIMER, TIP_DELAY, None);
            } else {
                let _ = KillTimer(self.input, TIP_TIMER);
            }
        }
        self.view.hover(if let Some(Hovered::Part(part)) = over { Some(part) } else { None })?;
        if let Some(bar) = &mut self.status.bar {
            bar.hover(if let Some(Hovered::Bar(i)) = over { Some(i) } else { None })?;
        }
        if self.tray_list.is_open && (was_over_list || matches!(over, Some(Hovered::TrayIcon(_)))) {
            self.show_tray_list()?;
        }
        Ok(())
    }

    pub(super) fn tip_text(&self, over: Hovered) -> Option<String> {
        let facts = &self.facts;
        let track = || facts.track.as_ref().map(|track| track.label.clone());
        Some(match over {
            Hovered::TrayIcon(i) => self.tray_icons.get(i)?.tip.clone(),
            Hovered::Panel(i) => self.panel.tip(i)?.0,
            Hovered::Bar(i) => self.status.bar.as_ref()?.tip(i)?,
            Hovered::Part(Part::Start) => "Start".into(),
            Hovered::Part(Part::Search) => "Search".into(),
            Hovered::Part(Part::App(i)) => facts.apps.get(i)?.name.clone(),
            Hovered::Part(Part::Previous) => "Previous".into(),
            Hovered::Part(Part::Next) => "Next".into(),
            Hovered::Part(Part::Music | Part::PlayPause) => track()?,
            Hovered::Part(Part::Usage) => match (&facts.usage, facts.usage_resets_at) {
                (Some((used, _)), Some(resets_at)) => {
                    format!("{used:.0}% of the 5-hour limit used, resets at {}", watch::local_time(resets_at))
                }
                _ => "No current Claude Code usage reading".into(),
            },
            Hovered::Part(Part::Tray) => "Background apps".into(),
            Hovered::Part(Part::Status) => {
                let charging = facts.battery.as_ref().is_some_and(|battery| battery.plugged_in);
                format!(
                    "{}{}",
                    facts.network.as_ref().map_or("No internet", |network| &network.name),
                    if charging { ", charging" } else { "" }
                )
            }
            Hovered::Part(Part::Clock) => format!("{}\nNotifications and calendar", watch::long_clock()),
            Hovered::Part(Part::Line) => return None,
        })
        .filter(|text| !text.trim().is_empty())
    }

    /// Where the thing under the mouse is on the screen.
    pub(super) fn hovered_place(&self, over: Hovered) -> Option<RECT> {
        let (origin, place) = match over {
            Hovered::Panel(i) => return self.panel.tip(i).map(|(_, place)| place),
            Hovered::Bar(i) => return self.status.bar.as_ref()?.place_of(i),
            Hovered::Part(part) => (self.place(), self.view.place_of(part)?),
            Hovered::TrayIcon(i) => {
                let mut list = RECT::default();
                unsafe { GetWindowRect(self.tray_list.window, &mut list) }.ok()?;
                (list, self.tray_cell(i))
            }
        };
        let (left, top) = (origin.left + place.x as i32, origin.top + place.y as i32);
        Some(RECT { left, top, right: left + place.width as i32, bottom: top + place.height as i32 })
    }

    pub(super) fn show_tip(&mut self) -> Result<()> {
        let _ = unsafe { KillTimer(self.input, TIP_TIMER) };
        let Some(over) =
            self.hovered.filter(|over| !self.menu_open && (!self.is_away || matches!(over, Hovered::Bar(_))))
        else {
            return Ok(());
        };
        let (Some(text), Some(place)) = (self.tip_text(over), self.hovered_place(over)) else { return Ok(()) };
        let scale = self.scale;
        let lines = text
            .lines()
            .map(|line| self.view.graphics().text(line, Font::Text, 12.0 * scale, 420.0 * scale))
            .collect::<Result<Vec<Text>>>()?;
        let (pad_x, pad_y) = (10.0 * scale, 6.0 * scale);
        let width = (lines.iter().map(|line| line.width).fold(0.0, f32::max) + 2.0 * pad_x).ceil();
        let height = (lines.iter().map(|line| line.height).sum::<f32>() + 2.0 * pad_y).ceil();
        let (clear, edge) = match (over, &self.status.bar) {
            (Hovered::Part(_), _) => (self.place(), self.settings.edge), // It stays off the whole dock.
            (Hovered::Bar(_), Some(bar)) => (
                bar.card.place,
                if place.top < (self.area.1 + self.area.3) / 2 { DockEdge::Top } else { DockEdge::Bottom },
            ),
            _ => (place, self.settings.edge),
        };
        let place = self.beside(edge, place, clear, (width as i32, height as i32), 8.0);
        self.tip.show(place, |pen, whole| {
            pen.fill(whole, 6.0 * scale, BACK)?;
            pen.outline(whole, 6.0 * scale, scale.round().max(1.0), 0x40FFFFFF)?;
            let mut y = pad_y;
            for line in &lines {
                pen.text(line, pad_x, y.round(), LIGHT)?;
                y += line.height;
            }
            Ok(())
        })
    }

    /// A place of this size where there is room next to something at this edge, centered on this part of it.
    pub(super) fn beside(
        &self,
        edge: DockEdge,
        part: RECT,
        clear: RECT,
        (width, height): (i32, i32),
        gap: f32,
    ) -> RECT {
        let gap = (gap * self.scale).round() as i32;
        let (x, y) = middle(part);
        let (left, top) = match edge {
            DockEdge::Bottom => (x - width / 2, clear.top - gap - height),
            DockEdge::Top => (x - width / 2, clear.bottom + gap),
            DockEdge::Left => (clear.right + gap, y - height / 2),
            DockEdge::Right => (clear.left - gap - width, y - height / 2),
        };
        keep_on(rect(self.screen), RECT { left, top, right: left + width, bottom: top + height })
    }
}
