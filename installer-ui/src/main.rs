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
    widgets::{Block, List, ListItem, ListState, Paragraph, Wrap},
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

    fn stage_label(self) -> Option<&'static str> {
        match self {
            Self::Welcome => None,
            Self::Settings => Some("基本設定"),
            Self::Disk => Some("ディスク選択"),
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
    timezones: Vec<String>,
    timezone_query: String,
    timezone_index: usize,
    disk_index: usize,
    disks: Vec<Disk>,
    selected_disk: Option<String>,
}

impl App {
    fn new() -> Self {
        Self {
            screen: Screen::Welcome,
            timezones: load_timezones(),
            timezone_query: String::new(),
            timezone_index: 0,
            disk_index: 0,
            disks: load_disks(),
            selected_disk: None,
        }
    }

    fn visible_timezone_indices(&self) -> Vec<usize> {
        let query = self.timezone_query.to_lowercase();
        self.timezones
            .iter()
            .enumerate()
            .filter_map(|(index, timezone)| {
                timezone.to_lowercase().contains(query.as_str()).then_some(index)
            })
            .collect()
    }

    fn handle_key(&mut self, key: KeyEvent) -> bool {
        if key.kind != KeyEventKind::Press {
            return true;
        }

        if key.code == KeyCode::Char('c')
            && key.modifiers.contains(KeyModifiers::CONTROL)
        {
            return false;
        }

        if self.screen != Screen::Settings
            && matches!(key.code, KeyCode::Char('q' | 'Q'))
        {
            return false;
        }

        match self.screen {
            Screen::Welcome => match key.code {
                KeyCode::Enter => self.screen = Screen::Settings,
                KeyCode::Esc | KeyCode::Backspace => return false,
                _ => {}
            },
            Screen::Settings => match key.code {
                KeyCode::Esc => {
                    if self.timezone_query.is_empty() {
                        self.screen = Screen::Welcome;
                    } else {
                        self.timezone_query.clear();
                        self.timezone_index = 0;
                    }
                }
                KeyCode::Backspace => {
                    if self.timezone_query.pop().is_none() {
                        self.screen = Screen::Welcome;
                    }
                    self.timezone_index = 0;
                }
                KeyCode::Up => {
                    self.timezone_index = self.timezone_index.saturating_sub(1);
                }
                KeyCode::Down => {
                    let count = self.visible_timezone_indices().len();
                    if count > 0 {
                        self.timezone_index = (self.timezone_index + 1).min(count - 1);
                    }
                }
                KeyCode::Enter => {
                    if !self.visible_timezone_indices().is_empty() {
                        self.screen = Screen::Disk;
                    }
                }
                KeyCode::Char(character)
                    if !key.modifiers.contains(KeyModifiers::CONTROL)
                        && !key.modifiers.contains(KeyModifiers::ALT) =>
                {
                    self.timezone_query.push(character);
                    self.timezone_index = 0;
                }
                _ => {}
            },
            Screen::Disk => match key.code {
                KeyCode::Esc | KeyCode::Backspace => self.screen = Screen::Settings,
                KeyCode::Up => self.disk_index = self.disk_index.saturating_sub(1),
                KeyCode::Down => {
                    if !self.disks.is_empty() {
                        self.disk_index = (self.disk_index + 1).min(self.disks.len() - 1);
                    }
                }
                KeyCode::Enter => {
                    self.selected_disk = self
                        .disks
                        .get(self.disk_index)
                        .map(|disk| disk.path.clone());
                }
                KeyCode::Char('r' | 'R') => {
                    self.disks = load_disks();
                    self.disk_index = 0;
                    self.selected_disk = None;
                }
                _ => {}
            },
        }

        true
    }
}

fn parse_timezones(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|timezone| !timezone.is_empty())
        .map(str::to_owned)
        .collect()
}

fn load_timezones() -> Vec<String> {
    let output = match Command::new("timedatectl").arg("list-timezones").output() {
        Ok(output) if output.status.success() => output,
        _ => return Vec::new(),
    };

    parse_timezones(&String::from_utf8_lossy(&output.stdout))
}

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

    if area.width < 60 || area.height < 17 {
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
        .constraints([Constraint::Length(2), Constraint::Min(10)])
        .split(area);

    draw_header(frame, sections[0], app.screen);

    match app.screen {
        Screen::Welcome => draw_welcome(frame, sections[1]),
        Screen::Settings => draw_settings(frame, sections[1], app),
        Screen::Disk => draw_disks(frame, sections[1], app),
    }
}

fn draw_header(frame: &mut Frame<'_>, area: Rect, screen: Screen) {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
        .split(area);

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("YOHAKU", Style::default().fg(Palette::INK).add_modifier(Modifier::BOLD)),
            Span::styled("  LINUX", Style::default().fg(Palette::SAPPHIRE).add_modifier(Modifier::BOLD)),
        ])),
        columns[0],
    );

    if let Some(label) = screen.stage_label() {
        frame.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(
                    format!("{:02} / 03", screen.number()),
                    Style::default().fg(Palette::SAPPHIRE).add_modifier(Modifier::BOLD),
                ),
                Span::styled(format!("  {label}"), Style::default().fg(Palette::MUTED)),
            ]))
            .alignment(Alignment::Right),
            columns[1],
        );
    }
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

    frame.render_widget(
        Paragraph::new("PRESS ENTER TO BEGIN")
            .style(Style::default().fg(Color::Rgb(126, 145, 164)))
            .alignment(Alignment::Center),
        sections[5],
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
        "使用する地域のタイムゾーンを選択してください。",
    );

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Min(4)])
        .split(content);

    let search_value = if app.timezone_query.is_empty() {
        "地域名・都市名で検索".to_owned()
    } else {
        app.timezone_query.clone()
    };
    let search_style = if app.timezone_query.is_empty() {
        Style::default().fg(Palette::MUTED)
    } else {
        Style::default().fg(Palette::INK)
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("検索  ", Style::default().fg(Palette::MUTED).add_modifier(Modifier::BOLD)),
            Span::styled(search_value, search_style),
        ])),
        sections[0],
    );

    let visible = app.visible_timezone_indices();
    if visible.is_empty() {
        let message = if app.timezones.is_empty() {
            "タイムゾーン一覧を読み込めませんでした。"
        } else {
            "一致するタイムゾーンがありません。"
        };
        frame.render_widget(
            Paragraph::new(message)
                .style(Style::default().fg(Palette::MUTED))
                .alignment(Alignment::Center),
            sections[1],
        );
        return;
    }

    let items = visible
        .iter()
        .map(|&index| ListItem::new(app.timezones[index].clone()))
        .collect::<Vec<_>>();

    let mut state = ListState::default();
    state.select(Some(app.timezone_index.min(items.len() - 1)));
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
    use super::{format_size, parse_lsblk_pairs, parse_timezones};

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
    fn parses_timedatectl_timezone_list() {
        assert_eq!(
            parse_timezones("Africa/Abidjan\nAsia/Tokyo\nUTC\n"),
            vec![
                "Africa/Abidjan".to_owned(),
                "Asia/Tokyo".to_owned(),
                "UTC".to_owned(),
            ]
        );
    }

    #[test]
    fn formats_disk_size_in_gib() {
        assert_eq!(format_size(40 * 1024 * 1024 * 1024), "40 GiB");
    }
}
