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
    disk_index: usize,
    disks: Vec<Disk>,
    uefi: bool,
    disk_check: Result<(), &'static str>,
    notice: Option<String>,
}

impl App {
    fn new() -> Self {
        Self::with_choices(load_timezones(), Vec::new())
    }

    fn with_choices(timezones: Vec<String>, disks: Vec<Disk>) -> Self {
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
            disk_index: 0,
            disks,
            uefi: false,
            disk_check: Err(UNKNOWN),
            notice: None,
        }
    }

    fn refresh_disks(&mut self) {
        self.disk_index = 0;
        self.disks = load_disks().unwrap_or_else(|_| {
            self.notice = Some(UNKNOWN.to_owned());
            Vec::new()
        });
    }

    fn recheck(&mut self) {
        self.refresh_network();
        self.uefi = std::path::Path::new("/sys/firmware/efi").is_dir();
        self.disk_check = self
            .disks
            .get(self.disk_index)
            .ok_or(UNKNOWN)
            .and_then(check_disk);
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
            if self.screen == Screen::Network && result.is_none() {
                self.notice = Some("ネットワークの確認に失敗しました。".to_owned());
            }
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> AppAction {
        if key.kind != KeyEventKind::Press {
            return AppAction::None;
        }

        if key.code == KeyCode::Char('c')
            && key.modifiers.contains(KeyModifiers::CONTROL)
        {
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
                            "ネットワーク未接続です。設定を続けられますが、インストールには接続が必要です。"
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
                        self.screen = Screen::Disk;
                        self.refresh_disks();
                    } else {
                        self.notice = Some(
                            "PC名は小文字英数字で始まり、英小文字・数字・ハイフンを使用できます。"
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
                KeyCode::Up => {
                    self.disk_index = self.disk_index.saturating_sub(1);
                }
                KeyCode::Down => {
                    if !self.disks.is_empty() {
                        self.disk_index = (self.disk_index + 1).min(self.disks.len() - 1);
                    }
                }
                KeyCode::Char('r') | KeyCode::Char('R') => {
                    self.refresh_disks();
                }
                KeyCode::Enter => {
                    if self.disks.get(self.disk_index).is_some() {
                        self.screen = Screen::Summary;
                        self.recheck();
                    } else {
                        self.notice = Some("インストール先にできるディスクがありません。".to_owned());
                    }
                }
                _ => {}
            },
            Screen::Summary => match key.code {
                KeyCode::Esc | KeyCode::Backspace => self.screen = Screen::Disk,
                KeyCode::Enter | KeyCode::Char('r' | 'R') => self.recheck(),
                _ => {}
            },
        }

        AppAction::None
    }

    fn advance_account(&mut self) {
        // Tab and arrow keys let users skip fields or revisit earlier values.
        if !valid_username(&self.username) {
            self.account_field = AccountField::Username;
            self.notice = Some(
                "ユーザー名は小文字英字または _ で始め、英小文字・数字・_・- を使用してください。"
                    .to_owned(),
            );
            return;
        }
        if self.account_field != AccountField::Username && !valid_password(&self.password) {
            self.account_field = AccountField::Password;
            self.notice = Some("パスワードを入力してください。コロン（:）は使用できません。".to_owned());
            return;
        }

        match self.account_field {
            AccountField::Username => self.account_field = AccountField::Password,
            AccountField::Password => self.account_field = AccountField::ConfirmPassword,
            AccountField::ConfirmPassword => {
                if self.password == self.password_confirmation {
                    self.screen = Screen::Hostname;
                } else {
                    self.notice = Some("パスワードが一致しません。もう一度入力してください。".to_owned());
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
    execute!(
        io::stdout(),
        LeaveAlternateScreen,
        crossterm::cursor::Show
    )?;

    let result = Command::new("nmtui").status();

    execute!(
        io::stdout(),
        EnterAlternateScreen,
        crossterm::cursor::Hide
    )?;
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

    ordered.extend(
        timezones
            .into_iter()
            .filter(|timezone| timezone != FIRST),
    );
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
            character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || *character == b'-'
        })
}

struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, crossterm::cursor::Show);
    }
}

mod gui;

fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--gui") {
        return gui::run();
    }
    enable_raw_mode()?;
    execute!(
        io::stdout(),
        EnterAlternateScreen,
        crossterm::cursor::Hide
    )?;
    let _guard = TerminalGuard;
    let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
    let mut app = App::new();

    loop {
        app.update_network_check();
        terminal.draw(|frame| draw(frame, &app))?;

        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                match app.handle_key(key) {
                    AppAction::None => {}
                    AppAction::Quit => break,
                    AppAction::OpenNetworkSettings => {
                        open_network_settings(&mut terminal, &mut app)?;
                    }
                }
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
    if area.width < 60 || area.height < 18 {
        frame.render_widget(
            Paragraph::new("画面を広げてください  /  推奨サイズ 80 x 24 以上")
                .style(Style::default().fg(Palette::INK).bg(Palette::BACKGROUND))
                .alignment(Alignment::Center),
            area,
        );
        return;
    }

    let area = centered_area(area, 88);
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .margin(2)
        .constraints([Constraint::Length(1), Constraint::Length(2), Constraint::Min(6)])
        .split(area);
    draw_header(frame, sections[0], app.screen);

    if let Some(notice) = &app.notice {
        let color = match app.screen {
            Screen::Summary => Palette::SAPPHIRE,
            _ => Palette::ERROR,
        };
        frame.render_widget(
            Paragraph::new(notice.as_str())
                .style(Style::default().fg(color).bg(Palette::BACKGROUND))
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
        Paragraph::new(title)
            .style(Style::default().fg(Palette::MUTED).add_modifier(Modifier::BOLD)),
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
                Style::default().fg(Palette::INK).add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "  LINUX",
                Style::default().fg(Palette::INK).add_modifier(Modifier::BOLD),
            ),
            Span::styled("  INSTALLER", Style::default().fg(Palette::MUTED)),
        ])),
        columns[0],
    );

    let stage = Line::from(vec![
        Span::styled(
            format!("{:02} / 07", screen.number()),
            Style::default().fg(Palette::SAPPHIRE).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("  {}", screen.stage_label()),
            Style::default().fg(Palette::MUTED),
        ),
    ]);
    frame.render_widget(Paragraph::new(stage).alignment(Alignment::Right), columns[1]);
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
            .style(Style::default().fg(Palette::INK).add_modifier(Modifier::BOLD))
            .alignment(Alignment::Center),
        sections[1],
    );
    frame.render_widget(
        Paragraph::new("Yohaku Linux のセットアップを体験できます。")
            .style(Style::default().fg(Palette::MUTED))
            .alignment(Alignment::Center),
        sections[2],
    );
    frame.render_widget(
        Paragraph::new("このプレビューではディスクに書き込みません。")
            .style(Style::default().fg(Palette::MUTED))
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: false }),
        sections[3],
    );
    frame.render_widget(
        Paragraph::new("Enter でセットアップを開始")
            .style(Style::default().fg(Palette::SAPPHIRE).add_modifier(Modifier::BOLD))
            .alignment(Alignment::Center),
        sections[4],
    );
}

fn draw_page_heading(
    frame: &mut Frame<'_>,
    area: Rect,
    title: &str,
    description: &str,
) -> Rect {
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(2), Constraint::Length(2), Constraint::Min(1)])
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
    sections[2]
}

fn draw_network(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let content = draw_page_heading(
        frame,
        area,
        "ネットワーク",
        "Yohaku Linuxのインストールにはインターネット接続が必要です。",
    );

    let (status, status_color, description) = if app.network_checking {
        (
            "接続を確認しています",
            Palette::SAPPHIRE,
            "N で接続設定を開くか、Enter で次へ進めます。",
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
            "N で接続設定、R で再確認、Enter で未接続のまま次へ。",
        )
    };

    let panel_content = draw_section(frame, content, "接続状態");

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
        "上下キーで地域を選び、Enter で決定します。日本は Asia/Tokyo です。",
    );

    if app.timezones.is_empty() {
        frame.render_widget(
            Paragraph::new("タイムゾーン一覧を読み込めませんでした。")
                .style(Style::default().fg(Palette::ERROR)),
            content,
        );
        return;
    }

    let list_area = draw_section(frame, content, "地域を選択");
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
        "ログイン情報を入力し、Enter で次の項目に進みます。",
    );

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
        .split(content);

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
        "ネットワーク上で使う名前を入力し、Enter で次へ進みます。",
    );

    let fields = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Length(2)])
        .split(content);

    draw_input_field(
        frame,
        fields[0],
        "ホスト名",
        &app.hostname,
        "yohaku",
        true,
    );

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
                .fg(if active { Palette::SAPPHIRE } else { Palette::MUTED })
                .add_modifier(if active { Modifier::BOLD } else { Modifier::empty() }),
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
        Style::default().fg(if active { Palette::SAPPHIRE } else { Palette::INK })
    };
    let display = if value.is_empty() {
        format!("{}{placeholder}", if active { "▏" } else { "" })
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
        "上下キーでディスクを選び、Enter で設定内容を確認します。",
    );

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(5), Constraint::Length(2)])
        .split(content);

    let list_area = draw_section(frame, sections[0], "候補のディスク");
    let table_sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(1)])
        .split(list_area);

    frame.render_widget(
        Paragraph::new("    デバイス                容量      モデル")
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
        state.select(Some(app.disk_index.min(app.disks.len().saturating_sub(1))));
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
        Paragraph::new("R で一覧を更新  /  20 GiB 以上の固定ディスク（USB を除く）")
            .style(Style::default().fg(Palette::MUTED))
            .wrap(Wrap { trim: false }),
        sections[1],
    );
}

fn draw_summary(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let disk = app
        .disks
        .get(app.disk_index)
        .map(|d| format!("{}  {}", d.path, d.size_label()))
        .unwrap_or_default();
    let status = |label, result: Result<&'static str, &'static str>| {
        let (message, color) = match result {
            Ok(text) => (text, Palette::SUCCESS),
            Err(text) => (text, Palette::ERROR),
        };
        Line::from(vec![
            Span::styled(label, Style::default().fg(Palette::MUTED)),
            Span::styled(message, Style::default().fg(color)),
        ])
    };
    let rows = vec![
        Line::from(vec![
            Span::styled("タイムゾーン       ", Style::default().fg(Palette::MUTED)),
            Span::styled(
                app.selected_timezone.as_str(),
                Style::default().fg(Palette::INK),
            ),
        ]),
        Line::from(vec![
            Span::styled("ユーザー名         ", Style::default().fg(Palette::MUTED)),
            Span::styled(app.username.as_str(), Style::default().fg(Palette::INK)),
        ]),
        Line::from(vec![
            Span::styled("PCの名前           ", Style::default().fg(Palette::MUTED)),
            Span::styled(app.hostname.as_str(), Style::default().fg(Palette::INK)),
        ]),
        Line::from(vec![
            Span::styled("インストール先     ", Style::default().fg(Palette::MUTED)),
            Span::styled(
                disk,
                Style::default()
                    .fg(Palette::INK)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::default(),
        status(
            "起動方式   ",
            if app.uefi {
                Ok("UEFI を検出")
            } else {
                Err("未確認。UEFI モードで起動してください")
            },
        ),
        if app.network_checking {
            Line::from("通信       GitHub に接続中…")
        } else {
            status(
                "通信       ",
                if app.network_connected {
                    Ok("GitHub に接続できました")
                } else {
                    Err("GitHub 接続失敗。ネットワーク画面で N")
                },
            )
        },
        status(
            "ディスク   ",
            app.disk_check
                .map(|_| "同一候補・マウントなし・swap 使用なし"),
        ),
        Line::default(),
        Line::from("プレビュー専用。消去・インストールは行いません。"),
        Line::from("R 再確認    Esc 戻る    Ctrl+C 終了"),
    ];
    let content = if area.height >= 15 {
        draw_page_heading(
            frame,
            area,
            "設定内容の確認",
            "実際の導入時には選択したディスク全体が消去されます。",
        )
    } else {
        area
    };
    frame.render_widget(
        Paragraph::new(rows).style(Style::default().fg(Palette::INK).bg(Palette::BACKGROUND)),
        content,
    );
}

const UNKNOWN: &str = "取得失敗。接続を確認し R で再確認";
const DISK_UNAVAILABLE: &str = "取得失敗。Esc → R で一覧を更新";
const CHANGED: &str = "変更・対象外。Esc → R で一覧を更新";
const COLUMNS: &str = "NAME,SIZE,MODEL,TYPE,RM,TRAN,RO,DISK-SEQ,KNAME,MOUNTPOINTS";

type Fields<'a> = HashMap<&'a str, &'a str>;

// lsblk --pairs hex-escapes embedded quotes. Reject partial or duplicate fields.
fn parse_lsblk_pairs(mut record: &str) -> Option<Fields<'_>> {
    let mut fields = HashMap::new();
    while !record.is_empty() {
        let (key, rest) = record.split_once("=\"")?;
        let (value, rest) = rest.split_once('"')?;
        if fields.insert(key, value).is_some() {
            return None;
        }
        record = rest.trim_start();
    }
    Some(fields)
}

fn command_text(command: &mut Command) -> Result<String, &'static str> {
    let output = command.output().map_err(|_| UNKNOWN)?;
    if !output.status.success() {
        return Err(UNKNOWN);
    }
    String::from_utf8(output.stdout).map_err(|_| UNKNOWN)
}

fn lsblk() -> Command {
    let mut cmd = Command::new("lsblk");
    cmd.args(["--bytes", "--paths", "--pairs", "--output", COLUMNS]);
    cmd
}

fn candidate(fields: &Fields) -> Result<Option<Disk>, &'static str> {
    let get = |key| fields.get(key).copied().ok_or(UNKNOWN);
    if get("TYPE")? != "disk"
        || get("RM")? != "0"
        || get("RO")? != "0"
        || get("TRAN")?.eq_ignore_ascii_case("usb")
    {
        return Ok(None);
    }
    let bytes = get("SIZE")?.parse().map_err(|_| UNKNOWN)?;
    if bytes < MIN_DISK_BYTES {
        return Ok(None);
    }
    let sequence = get("DISK-SEQ")?.parse().map_err(|_| UNKNOWN)?;
    let path = get("NAME")?;
    if sequence == 0 || !path.starts_with("/dev/") {
        return Err(UNKNOWN);
    }
    Ok(Some(Disk {
        path: path.to_owned(),
        bytes,
        sequence,
        model: get("MODEL")?.to_owned(),
    }))
}

fn load_disks() -> Result<Vec<Disk>, &'static str> {
    command_text(lsblk().arg("--nodeps"))?
        .lines()
        .filter_map(|line| {
            parse_lsblk_pairs(line)
                .ok_or(UNKNOWN)
                .and_then(|f| candidate(&f))
                .transpose()
        })
        .collect()
}

fn check_disk(disk: &Disk) -> Result<(), &'static str> {
    let tree = command_text(lsblk().arg(&disk.path)).map_err(|_| DISK_UNAVAILABLE)?;
    let swaps = command_text(Command::new("swapon").args([
        "--show",
        "--noheadings",
        "--raw",
        "--output",
        "NAME",
    ]))?;
    inspect_disk(disk, &tree, &swaps)
}

fn inspect_disk(disk: &Disk, tree: &str, swaps: &str) -> Result<(), &'static str> {
    let mut rows = tree
        .lines()
        .map(|line| parse_lsblk_pairs(line).ok_or(UNKNOWN));
    let root = rows.next().ok_or(UNKNOWN)??;
    if candidate(&root)?.as_ref() != Some(disk) {
        return Err(CHANGED);
    }
    if swaps.lines().any(|name| !name.starts_with('/')) {
        return Err(UNKNOWN);
    }
    for row in std::iter::once(Ok(root)).chain(rows) {
        let fields = row?;
        let name = fields.get("NAME").ok_or(UNKNOWN)?;
        let kernel = fields.get("KNAME").ok_or(UNKNOWN)?;
        if !name.starts_with("/dev/") || !kernel.starts_with("/dev/") {
            return Err(UNKNOWN);
        }
        let mounts = fields.get("MOUNTPOINTS").ok_or(UNKNOWN)?;
        if swaps.lines().any(|s| s == *name || s == *kernel) || mounts.contains("[SWAP]") {
            return Err("swap 使用中。Esc で別の候補を選択");
        }
        if !mounts.is_empty() {
            return Err("マウント中。Esc で別の候補を選択");
        }
    }
    Ok(())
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
    fn confirmation_rechecks_skipped_account_fields() {
        use super::{AccountField, App, Screen};

        let mut app = App::with_choices(vec![], vec![]);
        app.screen = Screen::Account;
        app.account_field = AccountField::ConfirmPassword;
        app.advance_account();
        assert!(app.screen == Screen::Account);
        assert!(app.account_field == AccountField::Username);

        app.username = "test".to_owned();
        app.account_field = AccountField::ConfirmPassword;
        app.advance_account();
        assert!(app.screen == Screen::Account);
        assert!(app.account_field == AccountField::Password);

        app.password = "example".to_owned();
        app.password_confirmation = app.password.clone();
        app.account_field = AccountField::ConfirmPassword;
        app.advance_account();
        assert!(app.screen == Screen::Hostname);
    }

    #[test]
    fn parses_quoted_values_with_spaces() {
        let fields = parse_lsblk_pairs(
            r#"NAME="/dev/vda" SIZE="42949672960" MODEL="QEMU HARDDISK" TYPE="disk" RM="0" TRAN="""#,
        ).unwrap();
        assert_eq!(fields.get("NAME").copied(), Some("/dev/vda"));
        assert_eq!(fields.get("MODEL").copied(), Some("QEMU HARDDISK"));
        assert_eq!(fields.get("TRAN").copied(), Some(""));
    }

    #[test]
    fn parses_empty_model() {
        let fields = parse_lsblk_pairs(
            r#"NAME="/dev/vda" SIZE="42949672960" MODEL="" TYPE="disk" RM="0" TRAN="""#,
        ).unwrap();
        assert_eq!(fields.get("MODEL").copied(), Some(""));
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
mod preflight_tests {
    use super::*;

    const ROOT: &str = r#"NAME="/dev/vda" SIZE="21474836480" MODEL="" TYPE="disk" RM="0" TRAN="" RO="0" DISK-SEQ="7" KNAME="/dev/vda" MOUNTPOINTS="""#;

    fn disk() -> Disk {
        candidate(&parse_lsblk_pairs(ROOT).unwrap())
            .unwrap()
            .unwrap()
    }

    #[test]
    fn rejects_changed_or_incomplete_snapshot() {
        for changed in [
            "",
            "DISK-SEQ=\"8\"",
            "TYPE=\"part\"",
            "TRAN=\"usb\"",
            "RO=\"1\"",
            "RM=\"1\"",
            "SIZE=\"21474836479\"",
            "MODEL=\"other\"",
            "NAME=\"/dev/vdb\"",
        ] {
            let key = changed.split('=').next().unwrap();
            let row = ROOT
                .split(' ')
                .map(|field| {
                    if field.starts_with(key) {
                        changed
                    } else {
                        field
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
            assert!(inspect_disk(&disk(), &row, "").is_err());
        }
        assert!(inspect_disk(&disk(), ROOT.trim_end_matches('"'), "").is_err());
        assert!(inspect_disk(&disk(), ROOT, "invalid").is_err());
        assert!(command_text(Command::new("false").arg("")).is_err());
    }

    #[test]
    fn checks_descendants_and_recovers_after_refresh() {
        let child = r#"NAME="/dev/mapper/data" KNAME="/dev/dm-0" MOUNTPOINTS="""#;
        let tree = format!("{ROOT}\n{child}");
        assert!(inspect_disk(&disk(), &tree, "/dev/dm-0\n").is_err());
        assert!(inspect_disk(&disk(), &tree, "/dev/vda").is_err());
        for mount in ["/mnt", "[SWAP]"] {
            assert!(
                inspect_disk(
                    &disk(),
                    &tree.replace("MOUNTPOINTS=\"\"", &format!("MOUNTPOINTS=\"{mount}\"")),
                    ""
                )
                .is_err()
            );
        }
        assert!(inspect_disk(&disk(), &tree, "/dev/zram0").is_ok());
        assert!(inspect_disk(&disk(), ROOT, "").is_ok());
    }

    #[test]
    fn returning_keeps_input_and_replaces_old_network_result() {
        let mut app = App::with_choices(vec![], vec![disk()]);
        app.screen = Screen::Summary;
        app.username = "test".into();
        for connected in [true, false, true] {
            let (tx, rx) = mpsc::channel();
            app.network_check = Some(rx);
            app.network_checking = true;
            tx.send(connected).unwrap();
            app.update_network_check();
            assert_eq!(app.network_connected, connected);
            assert!(!app.network_checking);
        }
        app.handle_key(KeyCode::Esc.into());
        assert!(app.screen == Screen::Disk);
        assert_eq!(app.username, "test");
    }
}
