//! Colour themes.

use ratatui::style::{Color, Modifier, Style};

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub mono: bool,
    pub dim: Color,
    pub border: Color,
    pub title: Color,
    pub accent: Color,
    pub selected_bg: Color,
    pub header_bg: Color,
    pub ok: Color,
    pub warn: Color,
    pub crit: Color,
    pub cpu: Color,
    pub cpu_sys: Color,
    pub mem: Color,
    pub mem_wired: Color,
    pub mem_compressed: Color,
    pub mem_cached: Color,
    pub gpu: Color,
    pub net_rx: Color,
    pub net_tx: Color,
    pub disk_r: Color,
    pub disk_w: Color,
    pub power: Color,
    pub temp: Color,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            mono: false,
            dim: Color::Indexed(245),
            border: Color::Indexed(240),
            title: Color::Indexed(117),
            accent: Color::Indexed(81),
            selected_bg: Color::Indexed(24),
            header_bg: Color::Indexed(236),
            ok: Color::Indexed(114),
            warn: Color::Indexed(221),
            crit: Color::Indexed(203),
            cpu: Color::Indexed(114),
            cpu_sys: Color::Indexed(203),
            mem: Color::Indexed(179),
            mem_wired: Color::Indexed(203),
            mem_compressed: Color::Indexed(141),
            mem_cached: Color::Indexed(67),
            gpu: Color::Indexed(177),
            net_rx: Color::Indexed(81),
            net_tx: Color::Indexed(213),
            disk_r: Color::Indexed(114),
            disk_w: Color::Indexed(209),
            power: Color::Indexed(221),
            temp: Color::Indexed(209),
        }
    }

    /// No colours: for NO_COLOR, screen readers and monochrome terminals.
    pub fn mono() -> Self {
        let c = Color::Reset;
        Self {
            mono: true,
            dim: c,
            border: c,
            title: c,
            accent: c,
            selected_bg: c,
            header_bg: c,
            ok: c,
            warn: c,
            crit: c,
            cpu: c,
            cpu_sys: c,
            mem: c,
            mem_wired: c,
            mem_compressed: c,
            mem_cached: c,
            gpu: c,
            net_rx: c,
            net_tx: c,
            disk_r: c,
            disk_w: c,
            power: c,
            temp: c,
        }
    }

    pub fn dim(&self) -> Style {
        Style::default().fg(self.dim)
    }

    pub fn border(&self) -> Style {
        Style::default().fg(self.border)
    }

    pub fn title(&self) -> Style {
        Style::default().fg(self.title).add_modifier(Modifier::BOLD)
    }

    pub fn selected(&self) -> Style {
        if self.mono {
            Style::default().add_modifier(Modifier::REVERSED)
        } else {
            Style::default()
                .bg(self.selected_bg)
                .add_modifier(Modifier::BOLD)
        }
    }

    pub fn header(&self) -> Style {
        if self.mono {
            Style::default().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
        } else {
            Style::default()
                .bg(self.header_bg)
                .add_modifier(Modifier::BOLD)
        }
    }

    /// Green -> yellow -> red by a 0..1 level.
    pub fn level(&self, frac: f64) -> Color {
        if frac >= 0.85 {
            self.crit
        } else if frac >= 0.6 {
            self.warn
        } else {
            self.ok
        }
    }
}
