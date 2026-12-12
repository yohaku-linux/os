use std::{collections::HashMap, io, process::Command};

use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph, Wrap},
    Frame, Terminal,
};

const MIN_DISK_BYTES: u64 = 20 * 1024 * 1024 * 1024;

struct Palette;

impl Palette {
    const BACKGROUND: Color = Color::Rgb(246, 250, 255);
    const SOFT_BLUE: Color = Color::Rgb(229, 241, 255);
    const INK: Color = Color::Rgb(22, 49, 77);
    const MUTED: Color = Color::Rgb(91, 119, 148);
    const SAPPHIRE: Color = Color::Rgb(35, 105, 207);
    const BLUE: Color = Color::Rgb(49, 137, 231);
    const AQUA: Color = Color::Rgb(49, 190, 220);
    const MINT: Color = Color::Rgb(83, 211, 194);
    const AURORA: Color = Color::Rgb(131, 119, 220);
    const WHITE: Color = Color::Rgb(255, 255, 255);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Welcome,
    Settings,
    Disk,
}

impl Screen {
    fn number(self) -> usize {
        match self {
            Self::Welcome => 1,
            Self::Settings => 2,
            Self::Disk => 3,
        }
    }
}

#[derive(Clone)]
struct Disk {
    path: String,
    bytes: u64,
    model: String,
}

impl Disk {
    fn size_label(&self) -> String {
        format_size(self.bytes)
    }
}

struct App {
    screen: Screen,
    timezone_index: usize,
    disk_index: usize,
    disks: Vec<Disk>,
    selected_disk: Option<String>,
}

impl App {
    fn new() -> Self {
        Self {
            screen: Screen::Welcome,
            timezone_index: 0,
            disk_index: 0,
            disks: load_disks(),
            selected_disk: None,
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> bool {
        if key.kind != KeyEventKind::Press {
            return true;
        }

        if matches!(key.code, KeyCode::Char('q' | 'Q'))
            || (key.code == KeyCode::Char('c')
                && key.modifiers.contains(KeyModifiers::CONTROL))
        {
            return false;
        }

        match key.code {
            KeyCode::Esc | KeyCode::Backspace => match self.screen {
                Screen::Welcome => return false,
                Screen::Settings => self.screen = Screen::Welcome,
                Screen::Disk => self.screen = Screen::Settings,
            },
            KeyCode::Up => match self.screen {
                Screen::Welcome => {}
                Screen::Settings => self.timezone_index = self.timezone_index.saturating_sub(1),
                Screen::Disk => self.disk_index = self.disk_index.saturating_sub(1),
            },
            KeyCode::Down => match self.screen {
                Screen::Welcome => {}
                Screen::Settings => {
                    self.timezone_index =
                        (self.timezone_index + 1).min(TIMEZONES.len().saturating_sub(1));
                }
                Screen::Disk => {
                    if !self.disks.is_empty() {
                        self.disk_index = (self.disk_index + 1).min(self.disks.len() - 1);
                    }
                }
            },
            KeyCode::Enter => match self.screen {
                Screen::Welcome => self.screen = Screen::Settings,
                Screen::Settings => self.screen = Screen::Disk,
                Screen::Disk => {
                    self.selected_disk = self
                        .disks
                        .get(self.disk_index)
                        .map(|disk| disk.path.clone());
                }
            },
            KeyCode::Char('r' | 'R') if self.screen == Screen::Disk => {
                self.disks = load_disks();
                self.disk_index = 0;
                self.selected_disk = None;
            }
            _ => {}
        }

        true
    }
}

const TIMEZONES: [(&str, &str); 4] = [
    ("Asia/Tokyo", "日本標準時  /  UTC+09:00"),
    ("Asia/Seoul", "韓国標準時  /  UTC+09:00"),
    ("UTC", "協定世界時  /  UTC+00:00"),
    ("America/Los_Angeles", "太平洋標準時  /  UTC-08:00"),
];

struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, crossterm::cursor::Show);
    }
}

fn main() -> io::Result<()> {
    enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen, crossterm::cursor::Hide)?;
    let _guard = TerminalGuard;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut app = App::new();

    loop {
        terminal.draw(|frame| draw(frame, &app))?;
        if let Event::Key(key) = event::read()? {
            if !app.handle_key(key) {
                break;
            }
        }
    }

    Ok(())
}

fn draw(frame: &mut Frame<'_>, app: &App) {
    let area = frame.area();
    frame.render_widget(
        Block::default().style(Style::default().bg(Palette::BACKGROUND)),
        area,
    );

    if area.width < 60 || area.height < 19 {
        frame.render_widget(
            Paragraph::new("画面を広げてください  /  推奨サイズ 80 x 24 以上")
                .style(Style::default().fg(Palette::INK).bg(Palette::BACKGROUND))
                .alignment(Alignment::Center),
            area,
        );
        return;
    }

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .margin(2)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(1),
            Constraint::Min(10),
            Constraint::Length(2),
        ])
        .split(area);

    draw_header(frame, sections[0], app.screen);
    draw_gloss_bar(frame, sections[1]);

    match app.screen {
        Screen::Welcome => draw_welcome(frame, sections[2]),
        Screen::Settings => draw_settings(frame, sections[2], app),
        Screen::Disk => draw_disks(frame, sections[2], app),
    }

    draw_footer(frame, sections[3], app.screen);
}

fn draw_header(frame: &mut Frame<'_>, area: Rect, screen: Screen) {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(70), Constraint::Percentage(30)])
        .split(area);

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("YOHAKU", Style::default().fg(Palette::INK).add_modifier(Modifier::BOLD)),
            Span::styled("  LINUX", Style::default().fg(Palette::SAPPHIRE).add_modifier(Modifier::BOLD)),
        ])),
        columns[0],
    );

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                format!("{:02}", screen.number()),
                Style::default().fg(Palette::SAPPHIRE).add_modifier(Modifier::BOLD),
            ),
            Span::styled("  /  03", Style::default().fg(Palette::MUTED)),
        ]))
        .alignment(Alignment::Right),
        columns[1],
    );
}

fn draw_gloss_bar(frame: &mut Frame<'_>, area: Rect) {
    if area.width == 0 {
        return;
    }

    let colors = [
        Palette::SAPPHIRE,
        Palette::BLUE,
        Palette::AQUA,
        Palette::MINT,
        Palette::AURORA,
    ];
    let spans = (0..area.width)
        .map(|index| {
            let ratio = if area.width <= 1 {
                0.0
            } else {
                index as f32 / (area.width - 1) as f32
            };
            let position = ratio * (colors.len() - 1) as f32;
            let left = position.floor() as usize;
            let right = (left + 1).min(colors.len() - 1);
            Span::styled(
                " ",
                Style::default().bg(mix(colors[left], colors[right], position - left as f32)),
            )
        })
        .collect::<Vec<_>>();

    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn mix(start: Color, end: Color, amount: f32) -> Color {
    let (Color::Rgb(sr, sg, sb), Color::Rgb(er, eg, eb)) = (start, end) else {
        return start;
    };
    let blend = |a: u8, b: u8| {
        (a as f32 + (b as f32 - a as f32) * amount)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color::Rgb(blend(sr, er), blend(sg, eg), blend(sb, eb))
}

fn draw_welcome(frame: &mut Frame<'_>, area: Rect) {
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(28),
            Constraint::Length(2),
            Constraint::Length(3),
            Constraint::Length(2),
            Constraint::Length(6),
            Constraint::Length(3),
            Constraint::Min(1),
        ])
        .split(area);

    frame.render_widget(
        Paragraph::new("YOHAKU LINUX")
            .style(Style::default().fg(Palette::SAPPHIRE).add_modifier(Modifier::BOLD))
            .alignment(Alignment::Center),
        sections[1],
    );
    frame.render_widget(
        Paragraph::new("余白から、はじめよう。")
            .style(Style::default().fg(Palette::INK).add_modifier(Modifier::BOLD))
            .alignment(Alignment::Center),
        sections[2],
    );
    frame.render_widget(
        Paragraph::new("このPCにYohaku Linuxをインストールします。")
            .style(Style::default().fg(Palette::MUTED))
            .alignment(Alignment::Center),
        sections[3],
    );

    let keycap = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Min(0), Constraint::Length(14), Constraint::Min(0)])
        .split(sections[5]);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            "↵  Enter",
            Style::default()
                .fg(Palette::SAPPHIRE)
                .add_modifier(Modifier::BOLD),
        )))
        .alignment(Alignment::Center)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Palette::BLUE))
                .style(Style::default().bg(Palette::SOFT_BLUE)),
        ),
        keycap[1],
    );
}

fn draw_page_heading(frame: &mut Frame<'_>, area: Rect, title: &str, description: &str) -> Rect {
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Length(1),
            Constraint::Min(1),
        ])
        .split(area);

    frame.render_widget(
        Paragraph::new(title)
            .style(Style::default().fg(Palette::INK).add_modifier(Modifier::BOLD)),
        sections[0],
    );
    frame.render_widget(
        Paragraph::new(description)
            .style(Style::default().fg(Palette::MUTED))
            .wrap(Wrap { trim: false }),
        sections[1],
    );

    sections[3]
}

fn draw_settings(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let content = draw_page_heading(
        frame,
        area,
        "タイムゾーン",
        "このPCで使用する地域と時刻を選択してください。",
    );

    let items = TIMEZONES
        .iter()
        .map(|(zone, description)| {
            ListItem::new(Line::from(vec![
                Span::styled(*zone, Style::default().fg(Palette::INK).add_modifier(Modifier::BOLD)),
                Span::styled(format!("     {description}"), Style::default().fg(Palette::MUTED)),
            ]))
        })
        .collect::<Vec<_>>();

    let mut state = ListState::default();
    state.select(Some(app.timezone_index));
    frame.render_stateful_widget(
        List::new(items)
            .highlight_style(
                Style::default()
                    .fg(Palette::SAPPHIRE)
                    .bg(Palette::SOFT_BLUE)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("  > "),
        content,
        &mut state,
    );
}

fn draw_disks(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let content = draw_page_heading(
        frame,
        area,
        "インストール先",
        "Yohaku Linuxをインストールするディスクを選択してください。",
    );

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Min(4),
            Constraint::Length(2),
        ])
        .split(content);

    frame.render_widget(
        Paragraph::new("デバイス                    容量        モデル")
            .style(Style::default().fg(Palette::MUTED).bg(Palette::SOFT_BLUE)),
        sections[0],
    );

    if app.disks.is_empty() {
        frame.render_widget(
            Paragraph::new("インストールに使用できるディスクが見つかりません。")
                .style(Style::default().fg(Palette::MUTED))
                .alignment(Alignment::Center),
            sections[1],
        );
    } else {
        let items = app
            .disks
            .iter()
            .map(|disk| {
                ListItem::new(Line::from(vec![
                    Span::styled(
                        format!("{:<20}", disk.path),
                        Style::default().fg(Palette::INK).add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("{:>10}    ", disk.size_label()),
                        Style::default().fg(Palette::SAPPHIRE),
                    ),
                    Span::styled(
                        if disk.model.is_empty() { "モデル名なし" } else { &disk.model },
                        Style::default().fg(Palette::MUTED),
                    ),
                ]))
            })
            .collect::<Vec<_>>();

        let mut state = ListState::default();
        state.select(Some(app.disk_index.min(app.disks.len().saturating_sub(1))));
        frame.render_stateful_widget(
            List::new(items)
                .highlight_style(
                    Style::default()
                        .fg(Palette::SAPPHIRE)
                        .bg(Palette::SOFT_BLUE)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol("  > "),
            sections[1],
            &mut state,
        );
    }

    let selection = app
        .selected_disk
        .as_deref()
        .map(|disk| format!("選択中  {disk}"))
        .unwrap_or_else(|| "インストール先を選択してください。".to_owned());
    frame.render_widget(
        Paragraph::new(selection)
            .style(Style::default().fg(Palette::SAPPHIRE).add_modifier(Modifier::BOLD)),
        sections[2],
    );
}

fn draw_footer(frame: &mut Frame<'_>, area: Rect, screen: Screen) {
    let message = match screen {
        Screen::Welcome => "Ctrl+C  終了",
        Screen::Settings | Screen::Disk => "↑ ↓ 移動   ·   ↵ 決定   ·   Esc 戻る   ·   Ctrl+C 終了",
    };
    let alignment = if screen == Screen::Welcome {
        Alignment::Right
    } else {
        Alignment::Center
    };
    frame.render_widget(
        Paragraph::new(message)
            .style(
                Style::default()
                    .fg(Color::Rgb(177, 192, 207))
                    .add_modifier(Modifier::DIM),
            )
            .alignment(alignment),
        area,
    );
}

fn parse_lsblk_pairs(record: &str) -> HashMap<String, String> {
    let bytes = record.as_bytes();
    let mut values = HashMap::new();
    let mut cursor = 0;

    while cursor < bytes.len() {
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() {
            break;
        }

        let key_start = cursor;
        while cursor < bytes.len() && bytes[cursor] != b'=' {
            cursor += 1;
        }
        if cursor >= bytes.len() {
            break;
        }
        let key = String::from_utf8_lossy(&bytes[key_start..cursor]).to_string();
        cursor += 1;

        let value = if cursor < bytes.len() && bytes[cursor] == b'"' {
            cursor += 1;
            let mut value = Vec::new();
            while cursor < bytes.len() {
                match bytes[cursor] {
                    b'\\' if cursor + 1 < bytes.len() => {
                        cursor += 1;
                        value.push(bytes[cursor]);
                        cursor += 1;
                    }
                    b'"' => {
                        cursor += 1;
                        break;
                    }
                    byte => {
                        value.push(byte);
                        cursor += 1;
                    }
                }
            }
            String::from_utf8_lossy(&value).to_string()
        } else {
            let value_start = cursor;
            while cursor < bytes.len() && !bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            String::from_utf8_lossy(&bytes[value_start..cursor]).to_string()
        };

        values.insert(key, value);
    }

    values
}

fn load_disks() -> Vec<Disk> {
    let output = match Command::new("lsblk")
        .args([
            "--bytes",
            "--nodeps",
            "--paths",
            "--noheadings",
            "--pairs",
            "--output",
            "NAME,SIZE,MODEL,TYPE,RM,TRAN",
        ])
        .output()
    {
        Ok(output) if output.status.success() => output,
        _ => return Vec::new(),
    };

    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let fields = parse_lsblk_pairs(line);
            if fields.get("TYPE").map(String::as_str) != Some("disk")
                || fields.get("RM").map(String::as_str) == Some("1")
                || fields
                    .get("TRAN")
                    .is_some_and(|transport| transport.eq_ignore_ascii_case("usb"))
            {
                return None;
            }

            let bytes = fields.get("SIZE")?.parse::<u64>().ok()?;
            if bytes < MIN_DISK_BYTES {
                return None;
            }

            Some(Disk {
                path: fields.get("NAME")?.clone(),
                bytes,
                model: fields.get("MODEL").cloned().unwrap_or_default(),
            })
        })
        .collect()
}

fn format_size(bytes: u64) -> String {
    format!("{:.0} GiB", bytes as f64 / 1024_f64.powi(3))
}

#[cfg(test)]
mod tests {
    use super::{format_size, parse_lsblk_pairs};

    #[test]
    fn parses_quoted_values_with_spaces() {
        let fields = parse_lsblk_pairs(
            r#"NAME="/dev/vda" SIZE="42949672960" MODEL="QEMU HARDDISK" TYPE="disk" RM="0" TRAN="""#,
        );
        assert_eq!(fields.get("NAME").map(String::as_str), Some("/dev/vda"));
        assert_eq!(fields.get("MODEL").map(String::as_str), Some("QEMU HARDDISK"));
        assert_eq!(fields.get("TRAN").map(String::as_str), Some(""));
    }

    #[test]
    fn parses_empty_model() {
        let fields = parse_lsblk_pairs(
            r#"NAME="/dev/vda" SIZE="42949672960" MODEL="" TYPE="disk" RM="0" TRAN="""#,
        );
        assert_eq!(fields.get("MODEL").map(String::as_str), Some(""));
    }

    #[test]
    fn formats_disk_size_in_gib() {
        assert_eq!(format_size(40 * 1024 * 1024 * 1024), "40 GiB");
    }
}
