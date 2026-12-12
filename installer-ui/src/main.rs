use std::{
    collections::HashMap,
    io,
    process::Command,
};

use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, List, ListItem, ListState, Paragraph, Wrap},
    Frame, Terminal,
};

const MIN_DISK_BYTES: u64 = 20 * 1024 * 1024 * 1024;

struct Palette;

impl Palette {
    const BACKGROUND: Color = Color::Rgb(246, 250, 255);
    const SOFT_BLUE: Color = Color::Rgb(232, 243, 255);
    const INK: Color = Color::Rgb(25, 54, 83);
    const MUTED: Color = Color::Rgb(103, 128, 153);
    const FAINT: Color = Color::Rgb(145, 166, 188);
    const SAPPHIRE: Color = Color::Rgb(38, 108, 210);
    const BLUE: Color = Color::Rgb(55, 139, 231);
    const AQUA: Color = Color::Rgb(57, 193, 222);
    const MINT: Color = Color::Rgb(93, 220, 207);
    const AURORA: Color = Color::Rgb(137, 128, 226);
    const WHITE: Color = Color::Rgb(255, 255, 255);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Welcome,
    Settings,
    Disk,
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
    status: String,
}

impl App {
    fn new() -> Self {
        let disks = load_disks();
        let status = if disks.is_empty() {
            "利用可能なディスクが見つかりません。".to_owned()
        } else {
            "ディスク情報を読み取りました。".to_owned()
        };

        Self {
            screen: Screen::Welcome,
            timezone_index: 0,
            disk_index: 0,
            disks,
            selected_disk: None,
            status,
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> bool {
        if key.kind != KeyEventKind::Press {
            return true;
        }

        if key.code == KeyCode::Char('q')
            || key.code == KeyCode::Char('Q')
            || (key.code == KeyCode::Char('c')
                && key.modifiers.contains(KeyModifiers::CONTROL))
        {
            return false;
        }

        match key.code {
            KeyCode::Esc | KeyCode::Backspace => match self.screen {
                Screen::Welcome => return false,
                Screen::Settings => self.screen = Screen::Welcome,
                Screen::Disk => {
                    self.screen = Screen::Settings;
                    self.status.clear();
                }
            },
            KeyCode::Up => match self.screen {
                Screen::Welcome => {}
                Screen::Settings => {
                    self.timezone_index = self.timezone_index.saturating_sub(1);
                }
                Screen::Disk => {
                    self.disk_index = self.disk_index.saturating_sub(1);
                }
            },
            KeyCode::Down => match self.screen {
                Screen::Welcome => {}
                Screen::Settings => {
                    self.timezone_index =
                        (self.timezone_index + 1).min(TIMEZONES.len().saturating_sub(1));
                }
                Screen::Disk => {
                    self.disk_index =
                        (self.disk_index + 1).min(self.disks.len().saturating_sub(1));
                }
            },
            KeyCode::Enter => match self.screen {
                Screen::Welcome => self.screen = Screen::Settings,
                Screen::Settings => {
                    self.screen = Screen::Disk;
                    self.status = format!(
                        "タイムゾーン: {} を選択中です。",
                        TIMEZONES[self.timezone_index].0
                    );
                }
                Screen::Disk => {
                    if let Some(disk) = self.disks.get(self.disk_index) {
                        self.selected_disk = Some(disk.path.clone());
                        self.status = format!(
                            "{} を選択しました。プレビューのため変更は行いません。",
                            disk.path
                        );
                    } else {
                        self.status = "選択できるディスクがありません。".to_owned();
                    }
                }
            },
            KeyCode::Char('r') | KeyCode::Char('R') if self.screen == Screen::Disk => {
                self.disks = load_disks();
                self.disk_index = 0;
                self.selected_disk = None;
                self.status = if self.disks.is_empty() {
                    "利用可能なディスクが見つかりません。".to_owned()
                } else {
                    "ディスク情報を更新しました。".to_owned()
                };
            }
            _ => {}
        }

        true
    }
}

const TIMEZONES: [(&str, &str); 4] = [
    ("Asia/Tokyo", "日本標準時 · UTC+09:00"),
    ("Asia/Seoul", "韓国標準時 · UTC+09:00"),
    ("UTC", "協定世界時 · UTC+00:00"),
    ("America/Los_Angeles", "太平洋標準時 · UTC−08:00"),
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
    execute!(
        io::stdout(),
        EnterAlternateScreen,
        crossterm::cursor::Hide
    )?;
    let _guard = TerminalGuard;

    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;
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

    if area.width < 76 || area.height < 22 {
        let message = Paragraph::new("画面を広げてください  ·  推奨サイズ 80 × 24 以上")
            .style(Style::default().fg(Palette::INK).bg(Palette::BACKGROUND))
            .alignment(Alignment::Center);
        frame.render_widget(message, area);
        return;
    }

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(1),
            Constraint::Min(10),
            Constraint::Length(2),
        ])
        .split(area);

    draw_header(frame, sections[0]);
    draw_gloss_bar(frame, sections[1]);
    draw_main(frame, sections[2], app);
    draw_footer(frame, sections[3], app.screen);
}

fn draw_header(frame: &mut Frame<'_>, area: Rect) {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
        .split(area);

    let brand = Paragraph::new(Line::from(vec![
        Span::styled(
            "YOHAKU",
            Style::default()
                .fg(Palette::INK)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("  LINUX", Style::default().fg(Palette::BLUE)),
    ]));
    frame.render_widget(brand, columns[0]);

    let label = Paragraph::new(Line::from(vec![
        Span::styled(
            "DESIGN PREVIEW",
            Style::default()
                .fg(Palette::SAPPHIRE)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled("   ·   READ ONLY", Style::default().fg(Palette::MUTED)),
    ]))
    .alignment(Alignment::Right);
    frame.render_widget(label, columns[1]);
}

fn draw_gloss_bar(frame: &mut Frame<'_>, area: Rect) {
    if area.width == 0 {
        return;
    }

    let gradient = [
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
            let segment = ratio * (gradient.len() - 1) as f32;
            let left = segment.floor() as usize;
            let right = (left + 1).min(gradient.len() - 1);
            let color = mix(gradient[left], gradient[right], segment - left as f32);
            Span::styled("━", Style::default().fg(color))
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

fn draw_main(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(22), Constraint::Min(1)])
        .split(area);

    draw_progress(frame, columns[0], app.screen);
    match app.screen {
        Screen::Welcome => draw_welcome(frame, columns[1]),
        Screen::Settings => draw_settings(frame, columns[1], app),
        Screen::Disk => draw_disks(frame, columns[1], app),
    }
}

fn draw_progress(frame: &mut Frame<'_>, area: Rect, current: Screen) {
    let stages = [
        ("01", "ようこそ", Screen::Welcome),
        ("02", "基本設定", Screen::Settings),
        ("03", "ディスク選択", Screen::Disk),
    ];

    let mut lines = vec![
        Line::from(Span::styled(
            "INSTALLATION",
            Style::default()
                .fg(Palette::FAINT)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];

    for (number, label, screen) in stages {
        let active = screen == current;
        let style = if active {
            Style::default()
                .fg(Palette::SAPPHIRE)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Palette::MUTED)
        };
        let marker = if active { "◆" } else { "◇" };
        lines.push(Line::from(vec![
            Span::styled(format!(" {marker} "), style),
            Span::styled(number, style),
        ]));
        lines.push(Line::from(Span::styled(
            format!("   {label}"),
            if active {
                Style::default()
                    .fg(Palette::INK)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Palette::MUTED)
            },
        )));
        lines.push(Line::from(""));
    }

    frame.render_widget(
        Paragraph::new(Text::from(lines))
            .style(Style::default().bg(Palette::BACKGROUND))
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn content_area(area: Rect) -> Rect {
    Layout::default()
        .direction(Direction::Vertical)
        .margin(1)
        .constraints([Constraint::Min(1)])
        .split(area)[0]
}

fn draw_welcome(frame: &mut Frame<'_>, area: Rect) {
    let area = content_area(area);
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(70), Constraint::Percentage(30)])
        .split(area);

    let left = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Length(4),
            Constraint::Length(2),
            Constraint::Min(1),
        ])
        .split(columns[0]);

    frame.render_widget(
        Paragraph::new("余白から、はじめよう。").style(
            Style::default()
                .fg(Palette::INK)
                .add_modifier(Modifier::BOLD),
        ),
        left[0],
    );
    frame.render_widget(
        Paragraph::new("静かに、整える。")
            .style(Style::default().fg(Palette::SAPPHIRE)),
        left[1],
    );
    frame.render_widget(
        Paragraph::new(
            "必要な設定を順番に確認しながら、\nこのPCにYohaku Linuxを準備します。\n\nまずは画面と操作感をご覧ください。",
        )
        .style(Style::default().fg(Palette::MUTED))
        .wrap(Wrap { trim: false }),
        left[2],
    );

    let action = Paragraph::new(Line::from(vec![
        Span::styled(
            "  Enter  ",
            Style::default()
                .fg(Palette::WHITE)
                .bg(Palette::SAPPHIRE)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            "  セットアップ画面を見る   →",
            Style::default()
                .fg(Palette::SAPPHIRE)
                .bg(Palette::SOFT_BLUE)
                .add_modifier(Modifier::BOLD),
        ),
    ]));
    frame.render_widget(action, left[3]);

    let mark = vec![
        Line::from(Span::styled("Y       Y", Style::default().fg(Palette::SAPPHIRE))),
        Line::from(Span::styled(" Y     Y ", Style::default().fg(Palette::BLUE))),
        Line::from(Span::styled("  Y   Y  ", Style::default().fg(Palette::AQUA))),
        Line::from(Span::styled("   Y Y   ", Style::default().fg(Palette::MINT))),
        Line::from(Span::styled("    Y    ", Style::default().fg(Palette::AURORA))),
        Line::from(""),
        Line::from(Span::styled(
            "PEARL  /  AURORA",
            Style::default()
                .fg(Palette::MUTED)
                .add_modifier(Modifier::BOLD),
        )),
    ];
    frame.render_widget(
        Paragraph::new(Text::from(mark))
            .alignment(Alignment::Center)
            .block(Block::default().style(Style::default().bg(Palette::SOFT_BLUE))),
        columns[1],
    );
}

fn draw_settings(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let area = content_area(area);
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Min(8),
            Constraint::Length(3),
        ])
        .split(area);

    frame.render_widget(
        Paragraph::new("基本設定")
            .style(Style::default().fg(Palette::INK).add_modifier(Modifier::BOLD)),
        sections[0],
    );
    frame.render_widget(
        Paragraph::new("使用するタイムゾーンを選択してください。")
            .style(Style::default().fg(Palette::MUTED)),
        sections[1],
    );

    let items = TIMEZONES
        .iter()
        .map(|(zone, description)| {
            ListItem::new(Line::from(vec![
                Span::styled("  ◉  ", Style::default().fg(Palette::SAPPHIRE)),
                Span::styled(
                    *zone,
                    Style::default()
                        .fg(Palette::INK)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    format!("    {description}"),
                    Style::default().fg(Palette::MUTED),
                ),
            ]))
        })
        .collect::<Vec<_>>();

    let mut state = ListState::default();
    state.select(Some(app.timezone_index));
    let list = List::new(items)
        .highlight_style(
            Style::default()
                .fg(Palette::WHITE)
                .bg(Palette::SAPPHIRE)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("  ▌ ");
    frame.render_stateful_widget(list, sections[2], &mut state);

    let selected = TIMEZONES[app.timezone_index];
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("選択中  ", Style::default().fg(Palette::MUTED)),
            Span::styled(
                selected.0,
                Style::default()
                    .fg(Palette::SAPPHIRE)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("   {}", selected.1),
                Style::default().fg(Palette::MUTED),
            ),
        ]))
        .style(Style::default().bg(Palette::SOFT_BLUE)),
        sections[3],
    );
}

fn draw_disks(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let area = content_area(area);
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Min(6),
            Constraint::Length(3),
            Constraint::Length(2),
        ])
        .split(area);

    frame.render_widget(
        Paragraph::new("インストール先のディスク")
            .style(Style::default().fg(Palette::INK).add_modifier(Modifier::BOLD)),
        sections[0],
    );
    frame.render_widget(
        Paragraph::new("接続されているディスクを読み取り専用で表示しています。")
            .style(Style::default().fg(Palette::MUTED)),
        sections[1],
    );

    if app.disks.is_empty() {
        frame.render_widget(
            Paragraph::new("利用可能なディスクがありません。\nQEMUの仮想ディスクを確認してください。")
                .style(Style::default().fg(Palette::MUTED))
                .alignment(Alignment::Center),
            sections[2],
        );
    } else {
        let items = app
            .disks
            .iter()
            .map(|disk| {
                let marker = if app.selected_disk.as_deref() == Some(disk.path.as_str()) {
                    "✓"
                } else {
                    " "
                };
                ListItem::new(Line::from(vec![
                    Span::styled(format!(" {marker}  "), Style::default().fg(Palette::AQUA)),
                    Span::styled(
                        format!("{:<14}", disk.path),
                        Style::default()
                            .fg(Palette::INK)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("{:>8}   ", disk.size_label()),
                        Style::default().fg(Palette::SAPPHIRE),
                    ),
                    Span::styled(
                        if disk.model.is_empty() {
                            "モデル名なし"
                        } else {
                            &disk.model
                        },
                        Style::default().fg(Palette::MUTED),
                    ),
                ]))
            })
            .collect::<Vec<_>>();

        let mut state = ListState::default();
        state.select(Some(app.disk_index.min(app.disks.len() - 1)));
        let list = List::new(items)
            .highlight_style(
                Style::default()
                    .fg(Palette::WHITE)
                    .bg(Palette::SAPPHIRE)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("  ▌ ");
        frame.render_stateful_widget(list, sections[2], &mut state);
    }

    let status = if app.status.is_empty() {
        "Enterで選択状態を確認できます。ディスクへの書き込みは行いません。"
    } else {
        &app.status
    };
    frame.render_widget(
        Paragraph::new(status)
            .style(Style::default().fg(Palette::SAPPHIRE).bg(Palette::SOFT_BLUE))
            .wrap(Wrap { trim: false }),
        sections[3],
    );
    frame.render_widget(
        Paragraph::new("USB・リムーバブル・20 GiB未満のデバイスは候補から除外します。")
            .style(Style::default().fg(Palette::FAINT)),
        sections[4],
    );
}

fn draw_footer(frame: &mut Frame<'_>, area: Rect, screen: Screen) {
    let keys = match screen {
        Screen::Welcome => "Enter  次へ                         Q  プレビューを終了",
        Screen::Settings => "↑ ↓  選択       Enter  次へ       Esc  戻る       Q  終了",
        Screen::Disk => "↑ ↓  選択       Enter  選択確認   R  再読込     Esc  戻る",
    };

    frame.render_widget(
        Paragraph::new(Line::from(vec![Span::styled(
            keys,
            Style::default()
                .fg(Palette::MUTED)
                .add_modifier(Modifier::BOLD),
        )]))
        .alignment(Alignment::Center),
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
        assert_eq!(
            fields.get("MODEL").map(String::as_str),
            Some("QEMU HARDDISK")
        );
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
