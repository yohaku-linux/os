use std::{
    collections::HashMap,
    io,
    process::Command,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::Duration,
};

use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, List, ListItem, ListState, Paragraph, Wrap},
};

const MIN_DISK_BYTES: u64 = 20 * 1024 * 1024 * 1024;

struct Palette;

impl Palette {
    const BACKGROUND: Color = Color::Rgb(255, 255, 255);
    const SOFT_GRAY: Color = Color::Rgb(245, 246, 248);
    const INPUT_BACKGROUND: Color = Color::Rgb(249, 249, 250);
    const INK: Color = Color::Rgb(34, 39, 45);
    const MUTED: Color = Color::Rgb(120, 126, 134);
    const SAPPHIRE: Color = Color::Rgb(65, 91, 132);
    const SUCCESS: Color = Color::Rgb(39, 133, 104);
    const ERROR: Color = Color::Rgb(180, 83, 83);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Welcome,
    Network,
    Timezone,
    Account,
    Hostname,
    Disk,
    Summary,
}

impl Screen {
    fn number(self) -> usize {
        match self {
            Self::Welcome => 1,
            Self::Network => 2,
            Self::Timezone => 3,
            Self::Account => 4,
            Self::Hostname => 5,
            Self::Disk => 6,
            Self::Summary => 7,
        }
    }

    fn stage_label(self) -> &'static str {
        match self {
            Self::Welcome => "ようこそ",
            Self::Network => "ネットワーク",
            Self::Timezone => "タイムゾーン",
            Self::Account => "ユーザーアカウント",
            Self::Hostname => "PCの名前",
            Self::Disk => "インストール先",
            Self::Summary => "設定内容の確認",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AccountField {
    Username,
    Password,
    ConfirmPassword,
}

impl AccountField {
    fn next(self) -> Self {
        match self {
            Self::Username => Self::Password,
            Self::Password => Self::ConfirmPassword,
            Self::ConfirmPassword => Self::Username,
        }
    }

    fn previous(self) -> Self {
        match self {
            Self::Username => Self::ConfirmPassword,
            Self::Password => Self::Username,
            Self::ConfirmPassword => Self::Password,
        }
    }
}

#[derive(PartialEq, Eq)]
struct Disk {
    sequence: u64,
    serial: String,
    wwn: String,
    path: String,
    bytes: u64,
    model: String,
}

impl Disk {
    fn size_label(&self) -> String {
        format_size(self.bytes)
    }
}

enum AppAction {
    None,
    Quit,
    OpenNetworkSettings,
}

struct App {
    screen: Screen,
    timezones: Vec<String>,
    timezone_index: usize,
    selected_timezone: String,
    account_field: AccountField,
    username: String,
    password: String,
    password_confirmation: String,
    hostname: String,
    network_connected: bool,
    network_checking: bool,
    network_check: Option<Receiver<bool>>,
    visited_disks: bool,
    summary_offset: usize,
    disk_index: Option<usize>,
    disks: Vec<Disk>,
    read_disks: fn() -> Vec<Disk>,
    notice: Option<String>,
}

impl App {
    fn new() -> Self {
        Self::with_sources(load_timezones(), load_disks)
    }

    fn with_sources(timezones: Vec<String>, read_disks: fn() -> Vec<Disk>) -> Self {
        let timezone_index = timezones
            .iter()
            .position(|timezone| timezone == "Asia/Tokyo")
            .unwrap_or(0);

        Self {
            screen: Screen::Welcome,
            timezones,
            timezone_index,
            selected_timezone: "Asia/Tokyo".to_owned(),
            account_field: AccountField::Username,
            username: String::new(),
            password: String::new(),
            password_confirmation: String::new(),
            hostname: "yohaku".to_owned(),
            network_connected: false,
            network_checking: false,
            network_check: None,
            visited_disks: false,
            summary_offset: 0,
            disk_index: None,
            disks: Vec::new(),
            read_disks,
            notice: None,
        }
    }

    fn refresh_network(&mut self) {
        let (sender, receiver) = mpsc::channel();
        self.network_checking = true;
        self.notice = None;
        self.network_check = Some(receiver);

        thread::spawn(move || {
            let _ = sender.send(check_network());
        });
    }

    fn update_network_check(&mut self) {
        let result = match self.network_check.as_ref().map(Receiver::try_recv) {
            Some(Ok(connected)) => Some(Some(connected)),
            Some(Err(TryRecvError::Disconnected)) => Some(None),
            Some(Err(TryRecvError::Empty)) | None => None,
        };

        if let Some(result) = result {
            self.network_check = None;
            self.network_checking = false;
            self.network_connected = result.unwrap_or(false);
            if self.screen == Screen::Network {
                self.notice = Some(match result {
                    Some(true) => "インターネット接続を確認しました。".to_owned(),
                    Some(false) => {
                        "接続を確認できません。ネットワーク設定を確認してください。".to_owned()
                    }
                    None => "ネットワークの確認に失敗しました。".to_owned(),
                });
            }
        }
    }

    fn handle_key(&mut self, key: KeyEvent, area: Rect) -> AppAction {
        if key.kind != KeyEventKind::Press || (too_small(area) && key.code == KeyCode::Enter) {
            return AppAction::None;
        }

        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return AppAction::Quit;
        }

        if self.screen == Screen::Welcome
            && matches!(key.code, KeyCode::Char('q') | KeyCode::Char('Q'))
        {
            return AppAction::Quit;
        }

        self.notice = None;

        match self.screen {
            Screen::Welcome => match key.code {
                KeyCode::Enter => {
                    self.screen = Screen::Network;
                    self.refresh_network();
                }
                KeyCode::Esc => return AppAction::Quit,
                _ => {}
            },
            Screen::Network => match key.code {
                KeyCode::Esc | KeyCode::Backspace => self.screen = Screen::Welcome,
                KeyCode::Char('n') | KeyCode::Char('N') => {
                    return AppAction::OpenNetworkSettings;
                }
                KeyCode::Char('r') | KeyCode::Char('R') => self.refresh_network(),
                KeyCode::Enter => {
                    self.screen = Screen::Timezone;
                    if !self.network_connected {
                        self.notice = Some(
                            "ネットワーク未接続です。設定を続けられますが、実際のインストール開始前に接続が必要です。"
                                .to_owned(),
                        );
                    }
                }
                _ => {}
            },
            Screen::Timezone => match key.code {
                KeyCode::Esc | KeyCode::Backspace => self.screen = Screen::Network,
                KeyCode::Up => {
                    self.timezone_index = self.timezone_index.saturating_sub(1);
                }
                KeyCode::Down => {
                    if !self.timezones.is_empty() {
                        self.timezone_index =
                            (self.timezone_index + 1).min(self.timezones.len() - 1);
                    }
                }
                KeyCode::Enter => {
                    if let Some(timezone) = self.timezones.get(self.timezone_index) {
                        self.selected_timezone = timezone.clone();
                        self.screen = Screen::Account;
                    } else {
                        self.notice = Some("タイムゾーン一覧を読み込めませんでした。".to_owned());
                    }
                }
                _ => {}
            },
            Screen::Account => match key.code {
                KeyCode::Esc => self.screen = Screen::Timezone,
                KeyCode::Tab | KeyCode::Down => {
                    self.account_field = self.account_field.next();
                }
                KeyCode::BackTab | KeyCode::Up => {
                    self.account_field = self.account_field.previous();
                }
                KeyCode::Backspace => self.remove_input_char(),
                KeyCode::Enter => self.advance_account(),
                KeyCode::Char(character)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    self.push_input_char(character);
                }
                _ => {}
            },
            Screen::Hostname => match key.code {
                KeyCode::Esc => self.screen = Screen::Account,
                KeyCode::Backspace => {
                    self.hostname.pop();
                }
                KeyCode::Enter => {
                    if valid_hostname(&self.hostname) {
                        let fresh = (self.read_disks)();
                        let first_visit = !self.visited_disks;
                        self.visited_disks = true;
                        if first_visit && !fresh.is_empty() {
                            self.screen = Screen::Disk;
                            self.disks = fresh;
                            self.disk_index = Some(0);
                        } else {
                            self.reset_disks(fresh);
                        }
                    } else {
                        self.notice = Some(
                            "PC名は英小文字・数字・ハイフンで1〜63文字です。先頭と末尾は英数字にしてください。"
                                .to_owned(),
                        );
                    }
                }
                KeyCode::Char(character)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    self.hostname.push(character);
                }
                _ => {}
            },
            Screen::Disk => match key.code {
                KeyCode::Esc | KeyCode::Backspace => self.screen = Screen::Hostname,
                KeyCode::Up | KeyCode::Down if !self.disks.is_empty() => {
                    self.disk_index = Some(match self.disk_index {
                        None => 0,
                        Some(i) if key.code == KeyCode::Up => i.saturating_sub(1),
                        Some(i) => (i + 1).min(self.disks.len() - 1),
                    });
                }
                KeyCode::Char('r' | 'R') => {
                    self.reset_disks((self.read_disks)());
                }
                KeyCode::Enter if self.check_disk() => {
                    self.summary_offset = 0;
                    self.screen = Screen::Summary;
                }
                _ => {}
            },
            Screen::Summary => match key.code {
                KeyCode::Esc | KeyCode::Backspace => self.screen = Screen::Disk,
                KeyCode::Up | KeyCode::Down if !too_small(area) => {
                    if let Some(view) = SummaryView::new(self, page_sections(area)[2]) {
                        let offset = self.summary_offset.min(view.max_offset());
                        self.summary_offset = if key.code == KeyCode::Up {
                            offset.saturating_sub(1)
                        } else {
                            (offset + 1).min(view.max_offset())
                        };
                    }
                }
                KeyCode::Enter
                    if SummaryView::new(self, page_sections(area)[2]).is_some()
                        && self.check_disk() =>
                {
                    self.notice = Some(
                        "設定内容を確認しました。ディスクへの書き込み処理はまだ接続されていません。"
                            .to_owned(),
                    );
                }
                _ => {}
            },
        }

        AppAction::None
    }

    fn current_disk(&self) -> Option<&Disk> {
        self.disks.get(self.disk_index?)
    }

    fn reset_disks(&mut self, disks: Vec<Disk>) {
        self.screen = Screen::Disk;
        self.disks = disks;
        self.disk_index = None;
        self.notice = Some(
            if self.disks.is_empty() {
                "候補がありません。Rキーで再取得できます。"
            } else {
                "一覧を更新しました。上下キーで選び直してください。"
            }
            .to_owned(),
        );
    }

    fn check_disk(&mut self) -> bool {
        let Some(selected) = self.current_disk() else {
            self.notice = Some("上下キーで選択、Rキーで一覧を更新できます。".to_owned());
            return false;
        };
        let fresh = (self.read_disks)();
        if fresh.iter().any(|disk| disk == selected) {
            return true;
        }
        self.reset_disks(fresh);
        false
    }

    fn advance_account(&mut self) {
        if self.account_field == AccountField::ConfirmPassword {
            if !valid_username(&self.username) {
                self.account_field = AccountField::Username;
            } else if !valid_password(&self.password) {
                self.account_field = AccountField::Password;
            }
        }
        match self.account_field {
            AccountField::Username => {
                if valid_username(&self.username) {
                    self.account_field = AccountField::Password;
                } else {
                    self.notice = Some(
                        "ユーザー名は小文字英字または _ で始め、英小文字・数字・_・- を使用してください。"
                            .to_owned(),
                    );
                }
            }
            AccountField::Password => {
                if valid_password(&self.password) {
                    self.account_field = AccountField::ConfirmPassword;
                } else {
                    self.notice = Some(
                        "パスワードを入力してください。コロン（:）は使用できません。".to_owned(),
                    );
                }
            }
            AccountField::ConfirmPassword => {
                if self.password == self.password_confirmation {
                    self.screen = Screen::Hostname;
                } else {
                    self.notice =
                        Some("パスワードが一致しません。もう一度入力してください。".to_owned());
                    self.password_confirmation.clear();
                }
            }
        }
    }

    fn push_input_char(&mut self, character: char) {
        match self.account_field {
            AccountField::Username => self.username.push(character),
            AccountField::Password => self.password.push(character),
            AccountField::ConfirmPassword => self.password_confirmation.push(character),
        }
    }

    fn remove_input_char(&mut self) {
        match self.account_field {
            AccountField::Username => {
                self.username.pop();
            }
            AccountField::Password => {
                self.password.pop();
            }
            AccountField::ConfirmPassword => {
                self.password_confirmation.pop();
            }
        }
    }
}

fn check_network() -> bool {
    Command::new("curl")
        .args([
            "--head",
            "--fail",
            "--silent",
            "--show-error",
            "--max-time",
            "5",
            "https://github.com/NixOS/nixpkgs",
        ])
        .output()
        .is_ok_and(|output| output.status.success())
}

fn open_network_settings(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> io::Result<()> {
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen, crossterm::cursor::Show)?;

    let result = Command::new("nmtui").status();

    execute!(io::stdout(), EnterAlternateScreen, crossterm::cursor::Hide)?;
    enable_raw_mode()?;
    terminal.clear()?;

    match result {
        Ok(_) => app.refresh_network(),
        Err(error) => {
            app.notice = Some(format!("ネットワーク設定を起動できませんでした: {error}"));
            app.refresh_network();
        }
    }

    Ok(())
}

fn parse_timezones(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|timezone| !timezone.is_empty())
        .map(str::to_owned)
        .collect()
}

fn prioritize_timezones(timezones: Vec<String>) -> Vec<String> {
    const FIRST: &str = "Asia/Tokyo";

    let mut ordered = Vec::with_capacity(timezones.len());
    if let Some(index) = timezones.iter().position(|timezone| timezone == FIRST) {
        ordered.push(timezones[index].clone());
    }

    ordered.extend(timezones.into_iter().filter(|timezone| timezone != FIRST));
    ordered
}

fn load_timezones() -> Vec<String> {
    let output = match Command::new("timedatectl").arg("list-timezones").output() {
        Ok(output) if output.status.success() => output,
        _ => return Vec::new(),
    };

    prioritize_timezones(parse_timezones(&String::from_utf8_lossy(&output.stdout)))
}

fn valid_username(value: &str) -> bool {
    let mut characters = value.bytes();
    let Some(first) = characters.next() else {
        return false;
    };

    (first.is_ascii_lowercase() || first == b'_')
        && characters.all(|character| {
            character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || character == b'_'
                || character == b'-'
        })
}

fn valid_password(value: &str) -> bool {
    !value.is_empty() && !value.contains(':')
}

fn valid_hostname(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > 63 {
        return false;
    }

    (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes[bytes.len() - 1].is_ascii_alphanumeric()
        && bytes.iter().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || *character == b'-'
        })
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
        app.update_network_check();
        let area = terminal.draw(|frame| draw(frame, &app))?.area;

        if event::poll(Duration::from_millis(100))?
            && let Event::Key(key) = event::read()?
        {
            if key.code == KeyCode::Enter && terminal.size()? != area.as_size() {
                continue;
            }
            match app.handle_key(key, area) {
                AppAction::None => {}
                AppAction::Quit => break,
                AppAction::OpenNetworkSettings => {
                    open_network_settings(&mut terminal, &mut app)?;
                }
            }
        }
    }

    Ok(())
}

fn too_small(area: Rect) -> bool {
    area.width < 60 || area.height < 18
}

fn page_sections(area: Rect) -> [Rect; 3] {
    Layout::default()
        .direction(Direction::Vertical)
        .margin(2)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(2),
            Constraint::Min(6),
        ])
        .areas(area)
}

fn draw(frame: &mut Frame<'_>, app: &App) {
    let area = frame.area();
    frame.render_widget(
        Block::default().style(Style::default().bg(Palette::BACKGROUND)),
        area,
    );
    if too_small(area) {
        frame.render_widget(
            Paragraph::new("画面を広げてください  /  推奨サイズ 80 x 24 以上")
                .style(Style::default().fg(Palette::INK).bg(Palette::BACKGROUND))
                .alignment(Alignment::Center),
            area,
        );
        return;
    }

    let sections = page_sections(area);
    draw_header(frame, sections[0], app.screen);

    if let Some(notice) = &app.notice {
        frame.render_widget(
            Paragraph::new(notice.as_str())
                .style(Style::default().fg(Palette::ERROR).bg(Palette::BACKGROUND))
                .alignment(Alignment::Left)
                .wrap(Wrap { trim: false }),
            sections[1],
        );
    }

    match app.screen {
        Screen::Welcome => draw_welcome(frame, sections[2]),
        Screen::Network => draw_network(frame, sections[2], app),
        Screen::Timezone => draw_timezones(frame, sections[2], app),
        Screen::Account => draw_account(frame, sections[2], app),
        Screen::Hostname => draw_hostname(frame, sections[2], app),
        Screen::Disk => draw_disks(frame, sections[2], app),
        Screen::Summary => draw_summary(frame, sections[2], app),
    }
}

fn centered_area(area: Rect, max_width: u16) -> Rect {
    let width = area.width.min(max_width);
    Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y,
        width,
        height: area.height,
    }
}

fn draw_section(frame: &mut Frame<'_>, area: Rect, title: &str) -> Rect {
    frame.render_widget(
        Paragraph::new(title).style(
            Style::default()
                .fg(Palette::MUTED)
                .add_modifier(Modifier::BOLD),
        ),
        Rect {
            x: area.x,
            y: area.y,
            width: area.width,
            height: 1,
        },
    );

    Rect {
        x: area.x,
        y: area.y.saturating_add(2),
        width: area.width,
        height: area.height.saturating_sub(2),
    }
}

fn draw_header(frame: &mut Frame<'_>, area: Rect, screen: Screen) {
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
        .split(area);

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                "YOHAKU",
                Style::default()
                    .fg(Palette::INK)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "  LINUX",
                Style::default()
                    .fg(Palette::INK)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled("  INSTALLER", Style::default().fg(Palette::MUTED)),
        ])),
        columns[0],
    );

    let stage = if screen == Screen::Welcome {
        Line::from(Span::styled(
            "WELCOME",
            Style::default()
                .fg(Palette::MUTED)
                .add_modifier(Modifier::BOLD),
        ))
    } else {
        Line::from(vec![
            Span::styled(
                format!("{:02} / 07", screen.number()),
                Style::default()
                    .fg(Palette::SAPPHIRE)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  {}", screen.stage_label()),
                Style::default().fg(Palette::MUTED),
            ),
        ])
    };
    frame.render_widget(
        Paragraph::new(stage).alignment(Alignment::Right),
        columns[1],
    );
}

fn draw_welcome(frame: &mut Frame<'_>, area: Rect) {
    let content = centered_area(
        Rect {
            y: area.y + 1,
            height: area.height.saturating_sub(2),
            ..area
        },
        96,
    );
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(28),
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Min(1),
        ])
        .split(content);

    frame.render_widget(
        Paragraph::new("余白から、はじめよう。")
            .style(
                Style::default()
                    .fg(Palette::INK)
                    .add_modifier(Modifier::BOLD),
            )
            .alignment(Alignment::Center),
        sections[1],
    );
    frame.render_widget(
        Paragraph::new("このPCにYohaku Linuxをインストールします。")
            .style(Style::default().fg(Palette::MUTED))
            .alignment(Alignment::Center),
        sections[2],
    );
    frame.render_widget(
        Paragraph::new("ネットワークからインストール先まで、必要なことだけを設定します。")
            .style(Style::default().fg(Palette::MUTED))
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: false }),
        sections[3],
    );
    frame.render_widget(
        Paragraph::new("Enter を押して開始")
            .style(
                Style::default()
                    .fg(Palette::SAPPHIRE)
                    .add_modifier(Modifier::BOLD),
            )
            .alignment(Alignment::Center),
        sections[4],
    );
}

fn draw_page_heading(frame: &mut Frame<'_>, area: Rect, title: &str, description: &str) -> Rect {
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2),
            Constraint::Length(2),
            Constraint::Min(1),
        ])
        .split(area);

    frame.render_widget(
        Paragraph::new(title).style(
            Style::default()
                .fg(Palette::INK)
                .add_modifier(Modifier::BOLD),
        ),
        sections[0],
    );
    frame.render_widget(
        Paragraph::new(description)
            .style(Style::default().fg(Palette::MUTED))
            .wrap(Wrap { trim: false }),
        sections[1],
    );
    sections[2]
}

fn draw_network(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let content = draw_page_heading(
        frame,
        area,
        "ネットワーク",
        "Yohaku Linuxのインストールにはインターネット接続が必要です。",
    );

    let panel_area = centered_area(content, 84);

    let (status, status_color, description) = if app.network_checking {
        (
            "接続を確認しています",
            Palette::SAPPHIRE,
            "ネットワーク設定を開く場合は N キー、接続を再確認する場合は R キーを押してください。",
        )
    } else if app.network_connected {
        (
            "接続を確認しました",
            Palette::SUCCESS,
            "インターネットに接続できています。Enterキーで次へ進めます。",
        )
    } else {
        (
            "接続を確認できません",
            Palette::ERROR,
            "N キーでネットワーク設定を開き、R キーで接続を再確認できます。Enterキーで設定を続けられます。",
        )
    };

    let panel_content = draw_section(frame, panel_area, "接続状態");

    let status_line = Line::from(vec![
        Span::styled("● ", Style::default().fg(status_color)),
        Span::styled(
            status,
            Style::default()
                .fg(status_color)
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    frame.render_widget(
        Paragraph::new(vec![
            status_line,
            Line::from(""),
            Line::from(Span::styled(
                description,
                Style::default().fg(Palette::MUTED),
            )),
        ])
        .style(Style::default().bg(Palette::BACKGROUND))
        .wrap(Wrap { trim: false }),
        panel_content,
    );
}

fn draw_timezones(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let content = draw_page_heading(
        frame,
        area,
        "タイムゾーン",
        "このPCで使用する地域と時刻を設定します。日本で使用する場合は Asia/Tokyo を選択してください。",
    );

    if app.timezones.is_empty() {
        frame.render_widget(
            Paragraph::new("タイムゾーン一覧を読み込めませんでした。")
                .style(Style::default().fg(Palette::ERROR)),
            content,
        );
        return;
    }

    let list_area = centered_area(content, 68);
    let list_area = draw_section(frame, list_area, "地域を選択");
    let items = app
        .timezones
        .iter()
        .map(|timezone| ListItem::new(timezone.clone()))
        .collect::<Vec<_>>();

    let mut state = ListState::default();
    state.select(Some(app.timezone_index.min(app.timezones.len() - 1)));

    frame.render_stateful_widget(
        List::new(items)
            .style(Style::default().fg(Palette::INK).bg(Palette::BACKGROUND))
            .highlight_style(
                Style::default()
                    .fg(Palette::SAPPHIRE)
                    .bg(Palette::SOFT_GRAY)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("  › "),
        list_area,
        &mut state,
    );
}

fn draw_account(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let content = draw_page_heading(
        frame,
        area,
        "ユーザーアカウント",
        "ログインに使用するユーザー名とパスワードを設定します。",
    );

    let panel_area = centered_area(content, 84);

    let password_mask = "*".repeat(app.password.chars().count());
    let confirmation_mask = "*".repeat(app.password_confirmation.chars().count());

    let fields = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Length(3),
            Constraint::Min(0),
        ])
        .split(panel_area);

    draw_input_field(
        frame,
        fields[0],
        "ユーザー名",
        &app.username,
        "英小文字で入力",
        app.account_field == AccountField::Username,
    );
    draw_input_field(
        frame,
        fields[2],
        "パスワード",
        &password_mask,
        "パスワードを入力",
        app.account_field == AccountField::Password,
    );
    draw_input_field(
        frame,
        fields[4],
        "パスワードの確認",
        &confirmation_mask,
        "もう一度入力",
        app.account_field == AccountField::ConfirmPassword,
    );
}

fn draw_hostname(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let content = draw_page_heading(
        frame,
        area,
        "PCの名前",
        "ネットワーク上でこのPCを識別する名前を設定します。",
    );

    let panel_area = centered_area(content, 84);
    let fields = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Length(2)])
        .split(panel_area);

    draw_input_field(frame, fields[0], "ホスト名", &app.hostname, "yohaku", true);

    frame.render_widget(
        Paragraph::new("小文字英数字とハイフンを使用できます。")
            .style(Style::default().fg(Palette::MUTED)),
        fields[1],
    );
}

fn draw_input_field(
    frame: &mut Frame<'_>,
    area: Rect,
    label: &str,
    value: &str,
    placeholder: &str,
    active: bool,
) {
    let label_area = Rect {
        x: area.x,
        y: area.y,
        width: area.width,
        height: 1,
    };
    frame.render_widget(
        Paragraph::new(label).style(
            Style::default()
                .fg(if active {
                    Palette::SAPPHIRE
                } else {
                    Palette::MUTED
                })
                .add_modifier(if active {
                    Modifier::BOLD
                } else {
                    Modifier::empty()
                }),
        ),
        label_area,
    );

    let input_area = Rect {
        x: area.x,
        y: area.y.saturating_add(1),
        width: area.width,
        height: 1,
    };
    let input_background = if active {
        Palette::SOFT_GRAY
    } else {
        Palette::INPUT_BACKGROUND
    };
    frame.render_widget(
        Block::default().style(Style::default().bg(input_background)),
        input_area,
    );

    let text_area = Rect {
        x: input_area.x.saturating_add(2),
        y: input_area.y,
        width: input_area.width.saturating_sub(3),
        height: 1,
    };
    let text_style = if value.is_empty() {
        Style::default().fg(Palette::MUTED)
    } else {
        Style::default().fg(if active {
            Palette::SAPPHIRE
        } else {
            Palette::INK
        })
    };
    let display = if value.is_empty() {
        format!("{placeholder}{}", if active { "▏" } else { "" })
    } else {
        format!("{value}{}", if active { "▏" } else { "" })
    };

    frame.render_widget(
        Paragraph::new(display).style(text_style.bg(input_background)),
        text_area,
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
        .constraints([Constraint::Min(5), Constraint::Length(2)])
        .split(content);

    let list_area = centered_area(sections[0], 104);
    let list_area = draw_section(frame, list_area, "利用可能なディスク");
    let table_sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(1)])
        .split(list_area);

    frame.render_widget(
        Paragraph::new("デバイス                    容量        モデル")
            .style(Style::default().fg(Palette::MUTED).bg(Palette::BACKGROUND)),
        table_sections[0],
    );

    if app.disks.is_empty() {
        frame.render_widget(
            Paragraph::new("インストールに使用できるディスクが見つかりません。")
                .style(Style::default().fg(Palette::MUTED).bg(Palette::BACKGROUND))
                .alignment(Alignment::Left),
            table_sections[1],
        );
    } else {
        let items = app
            .disks
            .iter()
            .map(|disk| {
                ListItem::new(Line::from(vec![
                    Span::styled(
                        format!("{:<20}", disk.path),
                        Style::default()
                            .fg(Palette::INK)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("{:>10}    ", disk.size_label()),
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
        state.select(app.disk_index);
        frame.render_stateful_widget(
            List::new(items)
                .style(Style::default().fg(Palette::INK).bg(Palette::BACKGROUND))
                .highlight_style(
                    Style::default()
                        .fg(Palette::SAPPHIRE)
                        .bg(Palette::SOFT_GRAY)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol("  › "),
            table_sections[1],
            &mut state,
        );
    }

    frame.render_widget(
        Paragraph::new(
            "USB接続・リムーバブルディスクと20 GiB未満のディスクは候補から除外しています。",
        )
        .style(Style::default().fg(Palette::MUTED))
        .wrap(Wrap { trim: false }),
        sections[1],
    );
}

struct SummaryView {
    details: Vec<Line<'static>>,
    fixed: Vec<Line<'static>>,
    viewport: Rect,
}

impl SummaryView {
    fn new(app: &App, area: Rect) -> Option<Self> {
        let disk = app.current_disk()?;
        let target = format!("インストール先  {}  {}", disk.path, disk.size_label());
        let mut identity = format!("接続番号  {}", disk.sequence);
        let with_model = format!("{identity}  {}", disk.model);
        let model_fits = Line::raw(&*with_model).width() <= usize::from(area.width);
        if model_fits {
            identity = with_model;
        }
        let fixed = vec![
            Line::styled(
                target,
                Style::default()
                    .fg(Palette::INK)
                    .add_modifier(Modifier::BOLD),
            ),
            Line::styled(identity, Style::default().fg(Palette::INK)),
            Line::styled(
                "実際のインストール時にこのディスクを消去します。",
                Style::default()
                    .fg(Palette::ERROR)
                    .add_modifier(Modifier::BOLD),
            ),
            Line::styled(
                "現在は確認のみで、書き込みは行いません。",
                Style::default().fg(Palette::MUTED),
            ),
        ];
        // Never let a wrapped or clipped target pass the same check used for Enter.
        if fixed
            .iter()
            .any(|line| line.width() > usize::from(area.width))
        {
            return None;
        }
        let mut viewport = centered_area(area, 88);
        if area.height >= 15 {
            viewport.y += 2;
            viewport.height -= 2;
        }
        viewport.height = viewport.height.checked_sub(fixed.len() as u16 + 1)?;
        if viewport.height == 0 {
            return None;
        }
        let mut details = Vec::new();
        for (label, value) in [
            ("タイムゾーン", app.selected_timezone.as_str()),
            ("ユーザー名", &app.username),
            ("PCの名前", &app.hostname),
            ("モデル", if model_fits { "" } else { &disk.model }),
        ] {
            if value.is_empty() {
                continue;
            }
            let text = Span::raw(format!("{label}  {value}"));
            let mut line = String::new();
            let mut width = 0;
            for g in text.styled_graphemes(Style::default()) {
                let next = Span::raw(g.symbol).width();
                if width + next > usize::from(viewport.width) {
                    details.push(Line::raw(std::mem::take(&mut line)));
                    width = 0;
                }
                line.push_str(g.symbol);
                width += next;
            }
            details.push(Line::raw(line));
        }
        Some(Self {
            details,
            fixed,
            viewport,
        })
    }

    fn max_offset(&self) -> usize {
        self.details
            .len()
            .saturating_sub(usize::from(self.viewport.height))
    }
}

fn draw_summary(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let Some(view) = SummaryView::new(app, area) else {
        frame.render_widget(
            Paragraph::new("対象を表示できません。画面を広げてください。")
                .wrap(Wrap { trim: false }),
            area,
        );
        return;
    };
    let offset = app.summary_offset.min(view.max_offset());
    if area.height >= 15 {
        draw_section(frame, centered_area(area, 88), "設定内容の確認");
    }
    let mut footer = area;
    footer.y = view.viewport.y + usize::from(view.viewport.height).min(view.details.len()) as u16;
    footer.height = area.bottom() - footer.y;
    let hint = if view.max_offset() > 0 {
        format!(
            "上下キーでスクロール  {} / {}",
            offset + 1,
            view.max_offset() + 1
        )
    } else {
        String::new()
    };
    let rows = view
        .details
        .into_iter()
        .skip(offset)
        .take(usize::from(view.viewport.height))
        .collect::<Vec<_>>();
    frame.render_widget(
        Paragraph::new(rows).style(Style::default().fg(Palette::INK)),
        view.viewport,
    );
    let mut fixed = view.fixed;
    fixed.insert(0, Line::styled(hint, Style::default().fg(Palette::MUTED)));
    let width = fixed.iter().map(Line::width).max().unwrap_or_default() as u16;
    frame.render_widget(Paragraph::new(fixed), centered_area(footer, width.max(88)));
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
            "NAME,SIZE,MODEL,TYPE,RM,TRAN,DISK-SEQ,SERIAL,WWN",
        ])
        .output()
    {
        Ok(output) if output.status.success() => output,
        _ => return Vec::new(),
    };

    parse_disks(&String::from_utf8_lossy(&output.stdout))
}

fn parse_disks(records: &str) -> Vec<Disk> {
    records
        .lines()
        .filter_map(|line| {
            let fields = parse_lsblk_pairs(line);
            if fields.get("TYPE").map(String::as_str) != Some("disk")
                || fields.get("RM").map(String::as_str) != Some("0")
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

            // Linux changes DISK-SEQ when a device is reattached, even at the same path.
            let sequence = fields.get("DISK-SEQ")?.parse::<u64>().ok()?;
            if sequence == 0 {
                return None;
            }
            Some(Disk {
                sequence,
                serial: fields.get("SERIAL")?.clone(),
                wwn: fields.get("WWN")?.clone(),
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
    use super::{
        format_size, parse_lsblk_pairs, parse_timezones, prioritize_timezones, valid_hostname,
        valid_password, valid_username,
    };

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
    fn moves_tokyo_to_the_top_and_preserves_other_timezone_order() {
        let ordered = prioritize_timezones(vec![
            "Europe/London".to_owned(),
            "America/New_York".to_owned(),
            "Asia/Tokyo".to_owned(),
            "Asia/Seoul".to_owned(),
            "Europe/Paris".to_owned(),
        ]);
        assert_eq!(
            ordered,
            vec![
                "Asia/Tokyo",
                "Europe/London",
                "America/New_York",
                "Asia/Seoul",
                "Europe/Paris",
            ]
        );
    }

    #[test]
    fn validates_usernames() {
        assert!(valid_username("user_1"));
        assert!(valid_username("_system"));
        assert!(!valid_username(""));
        assert!(!valid_username("User"));
        assert!(!valid_username("bad name"));
    }

    #[test]
    fn validates_passwords_without_printing_them() {
        assert!(valid_password("correct-horse"));
        assert!(!valid_password(""));
        assert!(!valid_password("bad:password"));
    }

    #[test]
    fn validates_hostnames() {
        assert!(valid_hostname("yohaku"));
        assert!(valid_hostname("yohaku-01"));
        assert!(!valid_hostname(""));
        assert!(!valid_hostname("-yohaku"));
        assert!(!valid_hostname("yohaku-"));
        assert!(!valid_hostname("Yohaku"));
        assert!(!valid_hostname("a".repeat(64).as_str()));
    }

    #[test]
    fn formats_disk_size_in_gib() {
        assert_eq!(format_size(40 * 1024 * 1024 * 1024), "40 GiB");
    }
}

#[cfg(test)]
mod navigation {
    use super::*;
    use KeyCode::*;

    fn disks() -> Vec<Disk> {
        ["a", "b"]
            .map(|name| Disk {
                sequence: if name == "a" { 1 } else { 2 },
                serial: String::new(),
                wwn: String::new(),
                path: format!("/dev/vd{name}"),
                model: format!("Model-{name}"),
                bytes: MIN_DISK_BYTES,
            })
            .into()
    }

    fn app(screen: Screen) -> App {
        let mut app = App::with_sources(vec!["Asia/Tokyo".into()], disks);
        app.screen = screen;
        app
    }

    fn press(app: &mut App, keys: &[KeyCode]) {
        press_at(app, keys, 80, 24);
    }

    fn press_at(app: &mut App, keys: &[KeyCode], w: u16, h: u16) {
        for &key in keys {
            app.handle_key(
                KeyEvent::new(key, KeyModifiers::NONE),
                Rect::new(0, 0, w, h),
            );
        }
    }

    #[test]
    fn removed_before_selection() {
        let mut app = app(Screen::Hostname);
        press(&mut app, &[Enter]);
        app.read_disks = Vec::new;
        press(&mut app, &[Enter]);
        assert!(app.screen == Screen::Disk && app.disks.is_empty());
    }

    #[test]
    fn removed_before_confirmation() {
        let mut app = app(Screen::Hostname);
        press(&mut app, &[Enter, Enter]);
        assert!(app.screen == Screen::Summary);
        app.read_disks = Vec::new;
        press(&mut app, &[Enter]);
        assert!(app.screen == Screen::Disk && app.disks.is_empty());
    }

    #[test]
    fn returning_from_hostname_does_not_silently_select_first_disk() {
        let mut app = app(Screen::Hostname);
        press(&mut app, &[Enter, Down, Enter, Esc, Esc, Enter, Enter]);
        assert!(app.screen == Screen::Disk && app.current_disk().is_none());
        press(&mut app, &[Up, Enter]);
        assert!(app.screen == Screen::Summary);
        assert_eq!(app.current_disk().unwrap().path, "/dev/vda");
    }

    #[test]
    fn tab_cannot_skip_validation() {
        let mut app = app(Screen::Account);
        press(&mut app, &[Tab, Tab, Enter]);
        assert!(app.screen == Screen::Account && app.notice.is_some());
    }

    #[test]
    fn replacement_at_same_path_requires_reselection() {
        for before_summary in [true, false] {
            let mut app = app(Screen::Hostname);
            press(&mut app, &[Enter]);
            if !before_summary {
                press(&mut app, &[Enter]);
            }
            app.read_disks = || {
                let mut fresh = disks();
                fresh[0].sequence += 10;
                fresh
            };
            press(&mut app, &[Enter, Enter]);
            assert!(app.screen == Screen::Disk && app.current_disk().is_none());
            press(&mut app, &[Down, Enter]);
            assert!(app.screen == Screen::Summary);
            assert_eq!(app.current_disk().unwrap().sequence, 11);
        }
    }

    fn render(app: &App, width: u16, height: u16) -> String {
        let mut terminal =
            Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .chunks(width.into())
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
            .replace(' ', "")
    }

    #[test]
    fn refresh_clears_highlight_and_summary_matches_new_row() {
        for (w, h) in [(100, 30), (80, 24), (60, 18)] {
            let mut app = app(Screen::Hostname);
            press(&mut app, &[Enter, Enter, Esc, Char('r'), Enter]);
            assert!(app.screen == Screen::Disk && app.current_disk().is_none());
            let page = render(&app, w, h);
            assert!(!page.contains('›') && !page.contains("消去"), "{page}");
            press(&mut app, &[Down, Down]);
            let page = render(&app, w, h);
            assert!(
                page.lines()
                    .any(|line| line.contains('›') && line.contains("/dev/vdb")),
                "{page}"
            );
            press(&mut app, &[Enter]);
            let page = render(&app, w, h);
            assert!(
                page.contains("/dev/vdb") && page.contains("Model-b") && !page.contains("/dev/vda"),
                "{page}"
            );
            assert!(page.contains("書き込み") && page.contains("消去"), "{page}");
            press(&mut app, &[Enter]);
            assert!(
                app.screen == Screen::Summary
                    && app.notice.as_deref().unwrap().contains("確認しました")
            );
        }
    }

    #[test]
    fn offline_and_input_errors_allow_correction_and_escape() {
        let mut app = app(Screen::Network);
        press(&mut app, &[Enter]);
        assert!(
            app.screen == Screen::Timezone && app.notice.as_deref().unwrap().contains("未接続")
        );
        press(&mut app, &[Enter, Char('a'), Tab, Tab, Enter]);
        assert!(app.screen == Screen::Account && app.account_field == AccountField::Password);
        press(&mut app, &[Char('x'), Enter, Char('y'), Enter]);
        assert!(app.password_confirmation.is_empty() && app.notice.is_some());
        press(&mut app, &[Char('x'), Enter, Char('-'), Enter]);
        assert!(app.screen == Screen::Hostname && app.notice.is_some());
        press(&mut app, &[Backspace, Enter, Enter]);
        assert!(app.screen == Screen::Summary);
        for screen in [
            Screen::Disk,
            Screen::Hostname,
            Screen::Account,
            Screen::Timezone,
            Screen::Network,
            Screen::Welcome,
        ] {
            press(&mut app, &[Esc]);
            assert!(app.screen == screen);
        }
    }

    #[test]
    fn disk_identity_and_eligibility() {
        let row = r#"NAME="/dev/vda" SIZE="21474836480" MODEL="Virtual disk" TYPE="disk" RM="0" TRAN="" DISK-SEQ="3" SERIAL="" WWN="""#;
        let parsed = parse_disks(row);
        assert_eq!(parsed.len(), 1);
        for field in ["SERIAL", "WWN", "MODEL"] {
            assert!(
                parsed
                    != parse_disks(
                        &row.replace(&format!("{field}=\""), &format!("{field}=\"changed"))
                    )
            );
        }
        for (from, to) in [
            ("DISK-SEQ", "missing"),
            ("21474836480", "21474836479"),
            ("RM=\"0", "RM=\"1"),
            ("TRAN=\"\"", "TRAN=\"usb\""),
        ] {
            assert!(parse_disks(&row.replace(from, to)).is_empty());
        }
    }

    #[test]
    fn empty_refresh_does_not_restore_first_visit() {
        let mut app = app(Screen::Hostname);
        app.read_disks = || vec![disks().remove(0)];
        press(&mut app, &[Enter, Enter]);
        assert!(app.screen == Screen::Summary);
        app.read_disks = Vec::new;
        press(&mut app, &[Enter, Esc]);
        assert!(app.screen == Screen::Hostname);
        app.read_disks = || vec![disks().remove(1)];
        press(&mut app, &[Enter, Enter, Enter]);
        assert!(app.screen == Screen::Disk && app.current_disk().is_none());
        press(&mut app, &[Down, Enter, Enter]);
        assert!(app.screen == Screen::Summary);
        assert_eq!(app.current_disk().unwrap().path, "/dev/vdb");
        assert!(app.notice.as_deref().unwrap().contains("確認しました"));
    }

    #[test]
    fn long_username_keeps_target_and_warning_visible() {
        let mut app = app(Screen::Hostname);
        app.username = format!("{}tail", "a".repeat(556));
        assert!(valid_username(&app.username));
        press(&mut app, &[Enter, Down, Enter]);
        for (w, h) in [(60, 22), (80, 24), (60, 18)] {
            let page = render(&app, w, h);
            assert!(
                page.contains("ユーザー名")
                    && (page.contains("tail") || page.contains("スクロール")),
                "{page}"
            );
            assert!(
                page.contains("/dev/vdb") && page.contains("消去します。"),
                "{page}"
            );
            press_at(&mut app, &[Down; 16], w, h);
            let end = render(&app, w, h);
            assert!(
                end.contains("tail")
                    && end.contains("/dev/vdb")
                    && end.contains("Model-b")
                    && end.contains("消去します。"),
                "{end}"
            );
            press_at(&mut app, &[Up; 16], w, h);
            assert_eq!(render(&app, w, h), page);
            press_at(&mut app, &[Enter], w, h);
            assert!(app.notice.as_deref().unwrap().contains("確認しました"));
            press_at(&mut app, &[Up], w, h);
        }
    }

    #[test]
    fn resizing_requires_a_visible_target_before_confirmation() {
        let mut app = app(Screen::Hostname);
        app.read_disks = || {
            let mut fresh = disks();
            fresh[0].path = format!("/dev/{}end", "a".repeat(36));
            fresh
        };
        press(&mut app, &[Enter, Enter]);
        for (w, h) in [(59, 22), (80, 17), (60, 22)] {
            assert!(render(&app, w, h).contains("広げてください"));
            press_at(&mut app, &[Enter], w, h);
            assert!(app.notice.is_none());
        }
        let page = render(&app, 80, 24);
        assert!(
            page.contains("end") && page.contains("消去します。"),
            "{page}"
        );
        press_at(&mut app, &[Enter], 80, 24);
        assert!(app.notice.as_deref().unwrap().contains("確認しました"));
    }
}
