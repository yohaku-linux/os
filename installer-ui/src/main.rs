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
    widgets::{Block, BorderType, Borders, List, ListItem, ListState, Paragraph, Wrap},
    Frame, Terminal,
};

const MIN_DISK_BYTES: u64 = 20 * 1024 * 1024 * 1024;

struct Palette;

impl Palette {
    const BACKGROUND: Color = Color::Rgb(243, 248, 255);
    const SOFT_BLUE: Color = Color::Rgb(229, 241, 255);
    const INK: Color = Color::Rgb(22, 49, 77);
    const MUTED: Color = Color::Rgb(91, 119, 148);
    const SAPPHIRE: Color = Color::Rgb(43, 112, 211);
    const PANEL_BORDER: Color = Color::Rgb(194, 216, 242);
    const PANEL_BACKGROUND: Color = Color::Rgb(255, 255, 255);
    const PANEL_SHADOW: Color = Color::Rgb(218, 231, 248);
    const AURORA_BLUE: Color = Color::Rgb(135, 184, 245);
    const AURORA_LILAC: Color = Color::Rgb(180, 174, 239);
    const AURORA_AQUA: Color = Color::Rgb(126, 207, 225);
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
    selected_disk: Option<String>,
    notice: Option<String>,
}

impl App {
    fn new() -> Self {
        let timezones = load_timezones();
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
            disks: load_disks(),
            selected_disk: None,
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
                    Some(false) => "接続を確認できません。ネットワーク設定を確認してください。".to_owned(),
                    None => "ネットワークの確認に失敗しました。".to_owned(),
                });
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
                        self.screen = Screen::Disk;
                        self.disks = load_disks();
                        self.disk_index = 0;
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
                    self.disks = load_disks();
                    self.disk_index = 0;
                    self.selected_disk = None;
                    self.notice = Some("ディスク一覧を更新しました。".to_owned());
                }
                KeyCode::Enter => {
                    if let Some(disk) = self.disks.get(self.disk_index) {
                        self.selected_disk = Some(disk.path.clone());
                        self.screen = Screen::Summary;
                    } else {
                        self.notice = Some("インストール先にできるディスクがありません。".to_owned());
                    }
                }
                _ => {}
            },
            Screen::Summary => match key.code {
                KeyCode::Esc | KeyCode::Backspace => self.screen = Screen::Disk,
                KeyCode::Enter => {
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

    fn advance_account(&mut self) {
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
                    self.notice =
                        Some("パスワードを入力してください。コロン（:）は使用できません。".to_owned());
                }
            }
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

fn main() -> io::Result<()> {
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
    draw_aurora_background(frame, area);

    if area.width < 60 || area.height < 18 {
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
        .margin(1)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(2),
            Constraint::Min(6),
        ])
        .split(area);

    draw_header(frame, sections[0], app.screen);

    if let Some(notice) = &app.notice {
        frame.render_widget(
            Paragraph::new(notice.as_str())
                .style(Style::default().fg(Palette::ERROR))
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

fn draw_aurora_background(frame: &mut Frame<'_>, area: Rect) {
    frame.render_widget(
        Block::default().style(Style::default().bg(Palette::BACKGROUND)),
        area,
    );

    let gradients = [
        [
            Color::Rgb(223, 239, 255),
            Color::Rgb(228, 232, 255),
            Color::Rgb(237, 231, 255),
            Color::Rgb(222, 244, 250),
            Color::Rgb(232, 242, 255),
        ],
        [
            Color::Rgb(234, 244, 255),
            Color::Rgb(237, 240, 255),
            Color::Rgb(243, 239, 255),
            Color::Rgb(234, 248, 252),
            Color::Rgb(241, 247, 255),
        ],
    ];

    for (row, colors) in gradients.iter().enumerate() {
        if row as u16 >= area.height {
            break;
        }

        let mut spans = Vec::new();
        let mut remaining = area.width as usize;
        for (index, color) in colors.iter().enumerate() {
            let segments_left = colors.len() - index;
            let width = if segments_left == 1 {
                remaining
            } else {
                remaining / segments_left
            };
            if width > 0 {
                spans.push(Span::styled(
                    " ".repeat(width),
                    Style::default().bg(*color),
                ));
                remaining -= width;
            }
        }

        frame.render_widget(
            Paragraph::new(Line::from(spans)),
            Rect {
                x: area.x,
                y: area.y + row as u16,
                width: area.width,
                height: 1,
            },
        );
    }
}

fn draw_aurora_rule(frame: &mut Frame<'_>, area: Rect) {
    if area.width == 0 || area.height == 0 {
        return;
    }

    let colors = [
        Palette::AURORA_BLUE,
        Palette::AURORA_LILAC,
        Palette::AURORA_AQUA,
        Color::Rgb(210, 231, 250),
    ];
    let mut spans = Vec::new();
    let mut remaining = area.width as usize;

    for (index, color) in colors.iter().enumerate() {
        let segments_left = colors.len() - index;
        let width = if segments_left == 1 {
            remaining
        } else {
            remaining / segments_left
        };
        if width > 0 {
            spans.push(Span::styled(
                "━".repeat(width),
                Style::default()
                    .fg(*color)
                    .bg(Palette::PANEL_BACKGROUND),
            ));
            remaining -= width;
        }
    }

    frame.render_widget(
        Paragraph::new(Line::from(spans)),
        Rect {
            height: 1,
            ..area
        },
    );
}

fn draw_gloss_panel(frame: &mut Frame<'_>, area: Rect, title: &str) -> Rect {
    if area.width > 2 && area.height > 2 {
        frame.render_widget(
            Block::default().style(Style::default().bg(Palette::PANEL_SHADOW)),
            Rect {
                x: area.x + 1,
                y: area.y + 1,
                width: area.width - 1,
                height: area.height - 1,
            },
        );
    }

    let panel = Block::default()
        .title(Span::styled(
            format!("  {title}  "),
            Style::default()
                .fg(Palette::SAPPHIRE)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Palette::PANEL_BORDER))
        .style(Style::default().bg(Palette::PANEL_BACKGROUND));

    let mut inner = panel.inner(area);
    frame.render_widget(panel, area);

    if inner.height >= 2 {
        draw_aurora_rule(
            frame,
            Rect {
                x: inner.x,
                y: inner.y,
                width: inner.width,
                height: 1,
            },
        );
        inner.y += 1;
        inner.height -= 1;
    }

    inner
}

fn draw_header(frame: &mut Frame<'_>, area: Rect, screen: Screen) {
    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1), Constraint::Min(0)])
        .split(area);
    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(58), Constraint::Percentage(42)])
        .split(sections[0]);

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                "◆ ",
                Style::default().fg(Palette::AURORA_AQUA),
            ),
            Span::styled(
                "YOHAKU",
                Style::default()
                    .fg(Palette::INK)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "  LINUX",
                Style::default()
                    .fg(Palette::SAPPHIRE)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                "  /  INSTALLER",
                Style::default().fg(Palette::MUTED),
            ),
        ])),
        columns[0],
    );

    let stage = if screen == Screen::Welcome {
        "LIVE INSTALLER".to_owned()
    } else {
        format!("  {:02} / 07   {}  ", screen.number(), screen.stage_label())
    };
    frame.render_widget(
        Paragraph::new(stage)
            .style(
                Style::default()
                    .fg(Palette::SAPPHIRE)
                    .bg(Palette::SOFT_BLUE)
                    .add_modifier(Modifier::BOLD),
            )
            .alignment(Alignment::Right),
        columns[1],
    );

    draw_aurora_rule(frame, sections[1]);
}

fn draw_welcome(frame: &mut Frame<'_>, area: Rect) {
    let card_width = area.width.saturating_sub(8).min(100);
    let card_height = area.height.saturating_sub(2);
    let card = Rect {
        x: area.x + area.width.saturating_sub(card_width) / 2,
        y: area.y + 1,
        width: card_width,
        height: card_height,
    };
    let content = draw_gloss_panel(frame, card, "WELCOME TO YOHAKU");

    let sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(27),
            Constraint::Length(2),
            Constraint::Length(1),
            Constraint::Length(3),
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
        Paragraph::new(
            "ネットワーク、地域、アカウント、PC名、インストール先を順番に設定します。",
        )
        .style(
            Style::default()
                .fg(Palette::MUTED)
                .bg(Palette::PANEL_BACKGROUND),
        )
        .alignment(Alignment::Center)
        .wrap(Wrap { trim: false }),
        sections[3],
    );
    frame.render_widget(
        Paragraph::new("PRESS ENTER TO BEGIN")
            .style(
                Style::default()
                    .fg(Palette::SAPPHIRE)
                    .bg(Palette::PANEL_BACKGROUND)
                    .add_modifier(Modifier::BOLD),
            )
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
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(2),
            Constraint::Length(1),
            Constraint::Min(1),
        ])
        .split(area);

    frame.render_widget(
        Paragraph::new(title)
            .style(
                Style::default()
                    .fg(Palette::INK)
                    .add_modifier(Modifier::BOLD),
            ),
        sections[0],
    );
    draw_aurora_rule(frame, sections[1]);
    frame.render_widget(
        Paragraph::new(description)
            .style(Style::default().fg(Palette::MUTED))
            .wrap(Wrap { trim: false }),
        sections[2],
    );

    sections[4]
}

fn draw_network(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let content = draw_page_heading(
        frame,
        area,
        "ネットワーク",
        "Yohaku Linuxのインストールにはインターネット接続が必要です。",
    );

    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(68),
            Constraint::Min(0),
        ])
        .split(content);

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

    let panel_area = columns[1];
    let panel_content = draw_gloss_panel(frame, panel_area, "接続状態");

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
        .style(Style::default().bg(Palette::PANEL_BACKGROUND))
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
                .style(Style::default().fg(Palette::ERROR))
                .alignment(Alignment::Center),
            content,
        );
        return;
    }

    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(52),
            Constraint::Min(0),
        ])
        .split(content);

    let panel_content = draw_gloss_panel(frame, columns[1], "地域を選択");
    let items = app
        .timezones
        .iter()
        .map(|timezone| ListItem::new(timezone.clone()))
        .collect::<Vec<_>>();

    let mut state = ListState::default();
    state.select(Some(app.timezone_index.min(app.timezones.len() - 1)));

    frame.render_stateful_widget(
        List::new(items)
            .style(
                Style::default()
                    .fg(Palette::INK)
                    .bg(Palette::PANEL_BACKGROUND),
            )
            .highlight_style(
                Style::default()
                    .fg(Palette::SAPPHIRE)
                    .bg(Palette::SOFT_BLUE)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("  › "),
        panel_content,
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

    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(72),
            Constraint::Min(0),
        ])
        .split(content);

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
        .split(columns[1]);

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

    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(72),
            Constraint::Min(0),
        ])
        .split(content);

    let fields = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Length(2)])
        .split(columns[1]);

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
    if area.width > 2 && area.height > 2 {
        frame.render_widget(
            Block::default().style(Style::default().bg(Palette::PANEL_SHADOW)),
            Rect {
                x: area.x + 1,
                y: area.y + 1,
                width: area.width - 1,
                height: area.height - 1,
            },
        );
    }

    let border_color = if active {
        Palette::SAPPHIRE
    } else {
        Palette::PANEL_BORDER
    };
    let panel = Block::default()
        .title(Span::styled(
            format!("  {label}  "),
            Style::default()
                .fg(if active { Palette::SAPPHIRE } else { Palette::MUTED })
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(border_color))
        .style(Style::default().bg(Palette::PANEL_BACKGROUND))
        .padding(ratatui::widgets::Padding::horizontal(2));
    let inner = panel.inner(area);
    frame.render_widget(panel, area);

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
        Paragraph::new(display).style(text_style.bg(Palette::PANEL_BACKGROUND)),
        inner,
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

    let panel_content = draw_gloss_panel(frame, sections[0], "利用可能なディスク");
    let table_sections = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Min(1)])
        .split(panel_content);

    frame.render_widget(
        Paragraph::new("デバイス                    容量        モデル")
            .style(
                Style::default()
                    .fg(Palette::MUTED)
                    .bg(Palette::SOFT_BLUE),
            ),
        table_sections[0],
    );

    if app.disks.is_empty() {
        frame.render_widget(
            Paragraph::new("インストールに使用できるディスクが見つかりません。")
                .style(
                    Style::default()
                        .fg(Palette::MUTED)
                        .bg(Palette::PANEL_BACKGROUND),
                )
                .alignment(Alignment::Center),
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
                .style(
                    Style::default()
                        .fg(Palette::INK)
                        .bg(Palette::PANEL_BACKGROUND),
                )
                .highlight_style(
                    Style::default()
                        .fg(Palette::SAPPHIRE)
                        .bg(Palette::SOFT_BLUE)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol("  › "),
            table_sections[1],
            &mut state,
        );
    }

    frame.render_widget(
        Paragraph::new("USB接続・リムーバブルディスクと20 GiB未満のディスクは候補から除外しています。")
            .style(Style::default().fg(Palette::MUTED))
            .wrap(Wrap { trim: false }),
        sections[1],
    );
}

fn draw_summary(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let content = draw_page_heading(
        frame,
        area,
        "設定内容の確認",
        "インストールを始める前に、設定内容を確認してください。",
    );

    let columns = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(76),
            Constraint::Min(0),
        ])
        .split(content);

    let disk = app.selected_disk.as_deref().unwrap_or("未選択");
    let rows = vec![
        Line::from(vec![
            Span::styled("タイムゾーン       ", Style::default().fg(Palette::MUTED)),
            Span::styled(app.selected_timezone.as_str(), Style::default().fg(Palette::INK)),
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
            Span::styled(disk, Style::default().fg(Palette::INK).add_modifier(Modifier::BOLD)),
        ]),
        Line::from(Span::styled(
            "選択したディスクの内容は、実際のインストール時に消去されます。",
            Style::default().fg(Palette::ERROR).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            "現在は画面と入力の確認段階です。ディスクへの書き込みは行いません。",
            Style::default().fg(Palette::MUTED),
        )),
    ];

    let panel_content = draw_gloss_panel(frame, columns[1], "インストール設定");
    frame.render_widget(
        Paragraph::new(rows)
            .style(Style::default().bg(Palette::PANEL_BACKGROUND))
            .wrap(Wrap { trim: false }),
        panel_content,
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
