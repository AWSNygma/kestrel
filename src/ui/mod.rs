//! Rendering.

pub mod detail;
pub mod dialogs;
pub mod hardware;
pub mod netdisk;
pub mod overview;
pub mod procs;
pub mod theme;
pub mod widgets;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::app::{App, TABS, Tab};
use crate::fmt;

pub const MIN_W: u16 = 60;
pub const MIN_H: u16 = 16;

pub fn draw(f: &mut Frame, app: &mut App) {
    let area = f.area();
    app.hit = Default::default();
    if area.width < MIN_W || area.height < MIN_H {
        let msg = format!(
            "terminal too small ({}x{}) — need at least {MIN_W}x{MIN_H}",
            area.width, area.height
        );
        f.render_widget(Paragraph::new(msg).style(app.theme.dim()), area);
        return;
    }
    let [top, body, bottom] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(area);
    draw_header(f, app, top);

    if app.snap.is_none() {
        widgets::empty_note(f, body, "collecting first sample…", &app.theme);
    } else {
        match app.tab {
            Tab::Overview => overview::draw(f, app, body),
            Tab::Processes => procs::draw(f, app, body),
            Tab::Network => netdisk::draw_network(f, app, body),
            Tab::Disk => netdisk::draw_disk(f, app, body),
            Tab::Hardware => hardware::draw(f, app, body),
        }
    }
    draw_footer(f, app, bottom);

    if app.detail.is_some() {
        detail::draw(f, app, body);
    }
    if app.dialog.is_some() {
        dialogs::draw(f, app, area);
    }
}

fn draw_header(f: &mut Frame, app: &mut App, area: Rect) {
    let t = &app.theme;
    let mut spans = vec![Span::styled(
        " kestrel ",
        Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
    )];
    let mut x = area.x + 9;
    for (i, tab) in TABS.iter().enumerate() {
        let label = format!(" {} {} ", i + 1, tab.title());
        let w = label.chars().count() as u16;
        let style = if *tab == app.tab {
            t.selected()
        } else {
            t.dim()
        };
        app.hit.tabs.push((
            Rect {
                x,
                y: area.y,
                width: w,
                height: 1,
            },
            *tab,
        ));
        spans.push(Span::styled(label, style));
        x += w;
    }
    let left_w: usize = spans.iter().map(|s| s.content.chars().count()).sum();

    // Right side: drop the least important parts until it fits.
    let mut right = String::new();
    if let Some(s) = &app.snap {
        let now = s.timestamp_ms / 1000;
        let host = app
            .info
            .hostname
            .split('.')
            .next()
            .unwrap_or("")
            .to_string();
        let up = format!(
            "up {}",
            fmt::duration_secs(now.saturating_sub(app.info.boot_time))
        );
        let iv = format!(
            "{:.1}s",
            app.collector
                .interval_ms
                .load(std::sync::atomic::Ordering::Relaxed) as f64
                / 1000.0
        );
        let mut parts: Vec<String> = vec![host, up, iv];
        if app.paused {
            parts.push("PAUSED".into());
        }
        let avail = (area.width as usize).saturating_sub(left_w + 1);
        while !parts.is_empty() {
            let candidate = format!("{} ", parts.join(" · "));
            if candidate.chars().count() <= avail {
                right = candidate;
                break;
            }
            parts.remove(0);
        }
    }
    let pad = (area.width as usize).saturating_sub(left_w + right.chars().count());
    spans.push(Span::raw(" ".repeat(pad)));
    spans.push(Span::styled(
        right,
        if app.paused {
            Style::default().fg(t.warn)
        } else {
            t.dim()
        },
    ));
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let t = &app.theme;
    if app.filter_editing {
        let line = Line::from(vec![
            Span::styled(
                " filter: ",
                Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
            ),
            Span::raw(app.filter.clone()),
            Span::styled("█", Style::default().fg(t.accent)),
            Span::styled(
                "   enter apply · esc clear · terms: name, user:x, pid:n, !exclude",
                t.dim(),
            ),
        ]);
        f.render_widget(Paragraph::new(line), area);
        return;
    }
    if let Some(s) = app.status_text() {
        let style = if s.error {
            Style::default().fg(t.crit)
        } else {
            Style::default().fg(t.ok)
        };
        f.render_widget(
            Paragraph::new(Span::styled(format!(" {}", s.text), style)),
            area,
        );
        return;
    }
    let hints: &[(&str, &str)] = if app.detail.is_some() {
        &[
            ("esc", "back"),
            ("tab", "section"),
            ("x", "signal"),
            ("z", "suspend"),
            ("E", "show env"),
            ("y", "copy cmd"),
            ("o", "reveal"),
        ]
    } else if app.tab == Tab::Processes {
        &[
            ("↵", "details"),
            ("/", "filter"),
            ("t", "tree"),
            ("a", "apps"),
            ("v", "view"),
            ("<>", "sort"),
            ("x", "signal"),
            ("u", "mine"),
            ("C", "columns"),
            ("?", "help"),
            ("q", "quit"),
        ]
    } else {
        &[
            ("1-5", "tabs"),
            ("/", "find process"),
            ("space", "pause"),
            ("[ ]", "interval"),
            ("?", "help"),
            ("q", "quit"),
        ]
    };
    let mut spans = Vec::new();
    for (k, v) in hints {
        spans.push(Span::styled(
            format!(" {k}"),
            Style::default().fg(t.accent).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(format!(" {v} "), t.dim()));
    }
    if let Some(s) = &app.snap {
        let w: usize = spans.iter().map(|s| s.content.chars().count()).sum();
        let right = format!("self {:.1}% cpu · {:.1}ms ", s.self_cpu_pct, s.collect_ms);
        if w + right.len() < area.width as usize {
            spans.push(Span::raw(" ".repeat(area.width as usize - w - right.len())));
            spans.push(Span::styled(right, t.dim()));
        }
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    use crate::app::{App, StartOptions, TABS, Tab};
    use crate::sys::{CollectorHandle, CollectorMsg, Options};
    use crate::table::{Preset, ViewMode};

    fn dump(term: &Terminal<TestBackend>) -> String {
        let buf = term.backend().buffer();
        let mut s = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                s.push_str(buf[(x, y)].symbol());
            }
            s.push('\n');
        }
        s
    }

    fn key(app: &mut App, c: KeyCode) {
        app.on_key(KeyEvent::new(c, KeyModifiers::NONE));
    }

    /// Renders every screen against live data at several sizes. Run with
    /// `cargo test render -- --nocapture` to eyeball the output.
    #[test]
    fn render_all_screens() {
        let h = CollectorHandle::spawn(Options {
            interval_ms: 500,
            per_process_net: true,
            sensors: true,
        });
        let info = match h.rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            CollectorMsg::Info(i) => *i,
            _ => panic!("expected info first"),
        };
        let start = StartOptions {
            tab: Tab::Overview,
            preset: Preset::General,
            columns: None,
            sort: None,
            desc: None,
            mode: ViewMode::Flat,
            filter: String::new(),
            theme: super::theme::Theme::dark(),
            only_mine: false,
            cpu_whole_machine: false,
        };
        let mut app = App::new(h, info, start);
        let mut got = 0;
        while got < 3 {
            if let Ok(CollectorMsg::Snapshot(s)) =
                app.collector.rx.recv_timeout(Duration::from_secs(10))
            {
                app.on_snapshot(s);
                got += 1;
            }
        }
        let dump_w: Option<u16> = std::env::var("KESTREL_DUMP")
            .ok()
            .and_then(|v| v.parse().ok());
        for (w, hgt) in [(160u16, 48u16), (100, 30), (60, 16), (40, 10)] {
            let mut term = Terminal::new(TestBackend::new(w, hgt)).unwrap();
            for tab in TABS {
                app.tab = *tab;
                term.draw(|f| super::draw(f, &mut app)).unwrap();
                if dump_w == Some(w) {
                    println!("===== {:?} {w}x{hgt} =====\n{}", tab, dump(&term));
                }
            }
            app.tab = Tab::Processes;
            for k in [
                KeyCode::Char('t'),
                KeyCode::Char('a'),
                KeyCode::Char('a'),
                KeyCode::Char('v'),
                KeyCode::Char('v'),
            ] {
                key(&mut app, k);
                term.draw(|f| super::draw(f, &mut app)).unwrap();
            }
            if dump_w == Some(w) {
                println!(
                    "===== processes view after keys {w}x{hgt} =====\n{}",
                    dump(&term)
                );
            }
            key(&mut app, KeyCode::Char('t'));
            key(&mut app, KeyCode::Enter);
            for _ in 0..5 {
                term.draw(|f| super::draw(f, &mut app)).unwrap();
                if dump_w == Some(w) {
                    println!("===== detail {w}x{hgt} =====\n{}", dump(&term));
                }
                key(&mut app, KeyCode::Tab);
            }
            key(&mut app, KeyCode::Esc);
            for c in ['?', 'x', 'N', 'C'] {
                key(&mut app, KeyCode::Char(c));
                term.draw(|f| super::draw(f, &mut app)).unwrap();
                if dump_w == Some(w) {
                    println!("===== dialog {c} {w}x{hgt} =====\n{}", dump(&term));
                }
                key(&mut app, KeyCode::Esc);
            }
            key(&mut app, KeyCode::Char('/'));
            for c in "zzzz-no-match".chars() {
                key(&mut app, KeyCode::Char(c));
            }
            term.draw(|f| super::draw(f, &mut app)).unwrap();
            key(&mut app, KeyCode::Esc);
            key(&mut app, KeyCode::Char('v'));
        }
    }
}
