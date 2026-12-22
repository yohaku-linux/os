use super::{AccountField, App, Screen, valid_hostname};
use gtk::{
    Box, Button, Entry, Label, ListBox,
    Orientation::*,
    ScrolledWindow, Window, gdk,
    gdk_pixbuf::{InterpType, Pixbuf},
    glib,
    prelude::*,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    io,
    process::{Child, Command},
    rc::Rc,
    sync::OnceLock,
    time::{Duration, Instant},
};

const ERASE_WARNING: &str = "インストール時は対象ディスクの全データを消去します。";

const CSS: &str = "
window, viewport, list, .welcome { background: white; }
* { color: #102641; font: 17px 'Noto Sans CJK JP'; }
.brand { font-weight: 700; }
.title { font-size: 32px; font-weight: 700; }
.small { font-size: 15px; color: #53657a; }
.warning { color: #aa3928; font-size: 16px; }
button, entry, row { background: white; border: 1px solid #dfe7ef; border-radius: 12px;
 padding: 11px 18px; box-shadow: none; min-height: 28px; }
row { margin: 3px; }
button.link { border-color: transparent; }
button.link label { color: #255799; }

button.arrow label { color: #255799; font-size: 21px; }
button:hover, row:hover { background: #f4f7fb; }
row:selected, button:focus { background: #edf5ff; }
button:focus label, row:selected label, button:hover label { color: #174e94; }
button:focus, entry:focus, row:focus { border-color: #255799; box-shadow: inset 0 0 0 1px #255799; outline: none; }
.wide * { font-size: 20px; }
.wide .title { font-size: 40px; }
.wide .small { font-size: 18px; }
.wide .warning { font-size: 18px; }
.wide button, .wide entry, .wide row { padding: 13px 22px; min-height: 32px; }
.wide button.arrow label { font-size: 25px; }
.compact .title { font-size: 26px; }
.compact button, .compact entry, .compact row { padding: 5px 18px; }
button, entry, row { border-radius: 12px; }
entry { border-color: #b7c7da; }
entry.joined { border-radius: 12px 0 0 12px; }
button.arrow, .wide button.arrow, .compact button.arrow {
 border-radius: 0 12px 12px 0; padding: 0; min-width: 48px;
 border-color: #b7c7da; border-left-width: 0; }
button.arrow:focus { border-color: #255799; }
button.edit, .wide button.edit, .compact button.edit {
 background: white; padding: 2px 10px; min-height: 28px; border-color: transparent; }
.wide button.edit { min-height: 40px; }
button.edit:hover, button.edit:focus { background: #edf5ff; }
button.edit label { color: #255799; }
button.edit label.small { color: #53657a; }
entry.invalid { border-color: #aa3928; box-shadow: inset 0 0 0 1px #aa3928; }
.notice { padding: 7px 12px; border-left: 3px solid #aa3928; background: #fff4ef; }
.drives row { border-radius: 12px; border-color: transparent; background: #f4f7fb; }
.drives row:hover { background: #eaf0f7; }
.drives row:focus, .drives row:selected { background: #e5f0ff; border-color: #255799; }
.drives row:hover label { color: #102641; }
.drives row:focus label, .drives row:selected label { color: #174e94; }
.drive-name { font-weight: 700; }
.chevron { color: #255799; font-weight: 700; }
entry selection { background: #255799; color: white; }
";

fn label(text: &str, class: &str) -> Label {
    let w = Label::new(Some(text));
    w.set_xalign(0.);
    w.set_line_wrap(true);
    w.set_max_width_chars(45);
    w.style_context().add_class(class);
    w
}

fn name(widget: &impl IsA<gtk::Widget>, text: &str) {
    if let Some(obj) = widget.accessible() {
        gtk::atk::prelude::AtkObjectExt::set_name(&obj, text);
    }
}

fn button(text: &str, class: &str, action: impl Fn() + 'static) -> Button {
    let b = Button::with_label(text);
    b.style_context().add_class(class);
    b.connect_clicked(move |_| action());
    b
}

fn disk_hint(message: &str) -> &str {
    match message {
        super::DISK_UNAVAILABLE => "ディスクを確認できません。Esc で一覧を更新します。",
        super::UNKNOWN => "ディスクの接続を確認し、再確認してください。",
        super::CHANGED => "対象が変わりました。Esc で戻り、選び直してください。",
        _ => message,
    }
}

fn previous(page: Screen) -> Screen {
    match page {
        Screen::Summary => Screen::Disk,
        Screen::Disk => Screen::Hostname,
        Screen::Hostname => Screen::Account,
        Screen::Account => Screen::Timezone,
        _ => Screen::Network,
    }
}

fn city(id: &str) -> &str {
    static CITIES: OnceLock<HashMap<String, String>> = OnceLock::new();
    let cities = CITIES.get_or_init(|| {
        let data = option_env!("YOHAKU_CITIES")
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        data.lines()
            .filter_map(|line| line.split_once('\t'))
            .map(|(id, city)| (id.to_owned(), city.to_owned()))
            .collect()
    });
    match id {
        "Asia/Tokyo" => "日本（東京）",
        _ => cities.get(id).map(String::as_str).unwrap_or(id),
    }
}

fn normalize(text: &str) -> String {
    text.trim().to_lowercase().replace('_', " ")
}

fn zone_indices(zones: &[String], selected: usize, query: &str) -> Vec<usize> {
    let q = normalize(query);
    let mut hits: Vec<_> = zones
        .iter()
        .enumerate()
        .filter_map(|(i, id)| {
            (normalize(id).contains(&q) || normalize(city(id)).contains(&q)).then_some(i)
        })
        .collect();
    if q.is_empty() && selected < zones.len() {
        hits[..=selected].rotate_right(1);
    }
    hits
}

fn show_path(disk: &super::Disk, disks: &[super::Disk]) -> bool {
    let model = disk.model.trim();
    model.is_empty() || disks.iter().filter(|d| d.model.trim() == model).count() > 1
}

fn drive_choice(disk: &super::Disk, wide: bool, path: bool) -> Box {
    let row = Box::new(Horizontal, 16);
    let icon = gtk::DrawingArea::new();
    let size = if wide { 36 } else { 28 };
    icon.set_size_request(size, size);
    icon.set_valign(gtk::Align::Center);
    icon.connect_draw(move |_, cr| {
        cr.scale(size as f64 / 32., size as f64 / 32.);
        cr.set_source_rgb(0.145, 0.341, 0.6);
        cr.set_line_width(1.8);
        cr.set_line_join(gtk::cairo::LineJoin::Round);
        cr.move_to(3., 18.);
        cr.line_to(7., 6.);
        cr.line_to(25., 6.);
        cr.line_to(29., 18.);
        cr.line_to(29., 26.);
        cr.line_to(3., 26.);
        cr.close_path();
        cr.line_to(29., 18.);
        cr.move_to(7., 22.);
        cr.line_to(14., 22.);
        let _ = cr.stroke();
        cr.arc(24., 22., 1.4, 0., std::f64::consts::TAU);
        let _ = cr.fill();
        glib::Propagation::Proceed
    });
    row.add(&icon);
    let id = Box::new(Vertical, 2);
    if !disk.model.trim().is_empty() {
        let model = label(&disk.model, "drive-name");
        model.set_line_wrap_mode(gtk::pango::WrapMode::WordChar);
        id.add(&model);
        if path {
            id.add(&label(&disk.path, "small"));
        }
    } else {
        id.add(&label(&disk.path, "drive-name"));
    }
    row.pack_start(&id, true, true, 0);
    row.add(&label(&disk.size_label(), "drive-name"));
    row.add(&label("›", "chevron"));
    row
}

// An edit can be cancelled even if the disk list changed or an input is invalid.
enum Edit {
    Choice,
    Account(String, String, String),
    Hostname(String),
    Disk(Vec<super::Disk>, usize),
}

impl Edit {
    fn start(app: &mut App, page: Screen) -> Self {
        match page {
            Screen::Account => Self::Account(
                app.username.clone(),
                app.password.clone(),
                app.password_confirmation.clone(),
            ),
            Screen::Hostname => Self::Hostname(app.hostname.clone()),
            Screen::Disk => Self::Disk(std::mem::take(&mut app.disks), app.disk_index),
            _ => Self::Choice,
        }
    }

    fn cancel(self, app: &mut App) {
        match self {
            Self::Account(user, pass, confirm) => {
                (app.username, app.password, app.password_confirmation) = (user, pass, confirm)
            }
            Self::Hostname(host) => app.hostname = host,
            Self::Disk(disks, index) => (app.disks, app.disk_index) = (disks, index),
            Self::Choice => {}
        }
    }
}

struct Ui {
    app: RefCell<App>,
    editing: RefCell<Option<Edit>>,
    all_zones: Cell<bool>,
    next_check: Cell<Instant>,
    body: Box,
    footer: Box,
    wide: bool,
    heading: Label,
    status: Label,
    progress: Label,
    network: Box,
    current: Button,
    settings: RefCell<Option<Child>>,
    error: Label,
}

impl Ui {
    fn action(self: &Rc<Self>, f: impl Fn(&Rc<Self>) + 'static) -> impl Fn() + 'static {
        let weak = Rc::downgrade(self);
        move || {
            if let Some(ui) = weak.upgrade() {
                f(&ui)
            }
        }
    }

    fn edit(self: &Rc<Self>, page: Screen) {
        self.editing
            .replace(Some(Edit::start(&mut self.app.borrow_mut(), page)));
        self.show(page);
    }

    fn advance(self: &Rc<Self>, next: Screen) {
        self.all_zones.set(false);
        self.show(if self.editing.take().is_some() {
            Screen::Summary
        } else {
            next
        });
    }

    fn back(self: &Rc<Self>) {
        let page = self.app.borrow().screen;
        if page == Screen::Welcome {
            return;
        }
        if self.all_zones.replace(false) {
            self.show(Screen::Timezone);
            return;
        }
        if let Some(edit) = self.editing.take() {
            edit.cancel(&mut self.app.borrow_mut());
            self.show(Screen::Summary);
        } else if page != Screen::Network {
            self.show(previous(page));
        }
    }

    fn show(self: &Rc<Self>, page: Screen) {
        for w in self.body.children() {
            self.body.remove(&w);
        }
        self.error.set_text("");
        self.heading.set_text(match page {
            Screen::Network => "ネットワーク",
            Screen::Timezone => "地域",
            Screen::Account => "アカウント",
            Screen::Hostname => "PC名",
            Screen::Disk => "ディスク",
            Screen::Summary => "確認",
            Screen::Welcome => unreachable!(),
        });
        name(&self.heading, page.stage_label());
        self.status.set_visible(page == Screen::Network);
        self.progress
            .set_text(&format!("{}   /   6", page.number() - 1));
        let mut app = self.app.borrow_mut();
        app.screen = page;
        app.notice = None;
        let mut focus: Option<gtk::Widget> = None;
        let footer = &self.footer;
        for w in footer.children() {
            footer.remove(&w);
        }
        match page {
            Screen::Network => {
                app.refresh_network();
                self.status.set_text("確認中…");
                self.current.set_label("このまま進む →");
                self.body.add(&self.current);
                focus = Some(self.current.clone().upcast());
                self.body.add(&button(
                    "接続設定",
                    "choice",
                    self.action(|ui| {
                        if ui.settings.borrow().is_some() {
                            return;
                        }
                        match Command::new("foot").args(["-e", "nmtui"]).spawn() {
                            Ok(child) => *ui.settings.borrow_mut() = Some(child),
                            Err(_) => ui
                                .error
                                .set_text("接続設定を開けません。再試行してください。"),
                        }
                    }),
                ));
            }
            Screen::Timezone if !self.all_zones.get() => {
                let tokyo = button(
                    "日本（東京）",
                    "choice",
                    self.action(|ui| {
                        let mut app = ui.app.borrow_mut();
                        app.selected_timezone = "Asia/Tokyo".to_owned();
                        app.timezone_index = app
                            .timezones
                            .iter()
                            .position(|id| id == "Asia/Tokyo")
                            .unwrap_or(0);
                        drop(app);
                        ui.advance(Screen::Account);
                    }),
                );
                let other = button(
                    "その他の地域",
                    "choice",
                    self.action(|ui| {
                        ui.all_zones.set(true);
                        ui.show(Screen::Timezone);
                    }),
                );
                focus = Some(
                    if app.selected_timezone == "Asia/Tokyo" {
                        tokyo.clone()
                    } else {
                        other.clone()
                    }
                    .upcast(),
                );
                self.body.add(&tokyo);
                self.body.add(&other);
            }
            Screen::Timezone | Screen::Disk => {
                let zones = page == Screen::Timezone;
                let list = ListBox::new();
                name(&list, page.stage_label());
                let mut order = None;
                if zones {
                    if app.timezones.is_empty() {
                        app.timezones = super::load_timezones();
                    }
                    let search = gtk::SearchEntry::new();
                    name(&search, "地域を検索");
                    self.body.add(&search);
                    let choices = Rc::new(app.timezones.clone());
                    let selected = app.timezone_index;
                    let indices = Rc::new(RefCell::new(Vec::new()));
                    let populate = {
                        let list = list.clone();
                        let indices = indices.clone();
                        move |query: &str| {
                            for row in list.children() {
                                list.remove(&row);
                            }
                            let hits = zone_indices(&choices, selected, query);
                            for &i in &hits {
                                let id = &choices[i];
                                let row = Box::new(Horizontal, 10);
                                row.add(&label(city(id), "choice"));
                                if city(id) != id && id != "Asia/Tokyo" {
                                    row.pack_end(&label(id, "small"), false, false, 0);
                                }
                                list.add(&row);
                            }
                            *indices.borrow_mut() = hits;
                            list.show_all();
                            list.select_row(list.row_at_index(0).as_ref());
                        }
                    };
                    populate("");
                    order = Some(indices);
                    let empty = label("該当する地域がありません", "small");
                    empty.show();
                    list.set_placeholder(Some(&empty));
                    search.connect_changed(move |s| populate(&s.text()));
                    let results = list.clone();
                    search.connect_activate(move |_| {
                        if let Some(row) = results.selected_row() {
                            row.activate();
                        }
                    });
                    let results = list.clone();
                    search.connect_key_press_event(move |_, event| {
                        if event.keyval() == gdk::keys::constants::Down {
                            if let Some(row) = results.selected_row() {
                                row.grab_focus();
                                return glib::Propagation::Stop;
                            }
                        }
                        glib::Propagation::Proceed
                    });
                    focus = Some(search.upcast());
                } else {
                    // Keep the previous device focused only if its full identity still matches.
                    let old_index = app.disk_index;
                    let previous = std::mem::take(&mut app.disks);
                    app.refresh_disks();
                    let edit = self.editing.borrow();
                    let old = match edit.as_ref() {
                        Some(Edit::Disk(disks, index)) => disks.get(*index),
                        _ => previous.get(old_index),
                    };
                    if let Some(old) = old {
                        app.disk_index = app.disks.iter().position(|disk| disk == old).unwrap_or(0);
                    }
                    list.style_context().add_class("drives");
                    for disk in &app.disks {
                        list.add(&drive_choice(disk, self.wide, show_path(disk, &app.disks)));
                    }
                }
                if list.row_at_index(0).is_none() {
                    let problem = if zones {
                        "地域を取得できません。Esc で戻り、再試行してください。"
                    } else if app.notice.is_some() {
                        "ディスク情報を取得できません。接続を確認してください。"
                    } else {
                        "対象がありません。20 GiB 以上の書き込み可能な内蔵ディスクを確認してください。"
                    };
                    if zones {
                        self.error.set_text(problem);
                    } else {
                        self.body.add(&label(problem, "warning"));
                    }
                } else {
                    let scroll = ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
                    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
                    scroll.set_min_content_height(match (zones, self.wide) {
                        (true, true) => 3 * 66,
                        (true, false) => 4 * 46,
                        (false, true) => 300,
                        (false, false) => 200,
                    });
                    scroll.add(&list);
                    self.body.add(&scroll);
                    if !zones {
                        focus = list.row_at_index(app.disk_index as i32).map(|r| r.upcast());
                    }
                    let weak = Rc::downgrade(self);
                    list.connect_row_activated(move |_, row| {
                        let Some(ui) = weak.upgrade() else { return };
                        let i = row.index() as usize;
                        let mut app = ui.app.borrow_mut();
                        if zones {
                            let i = order.as_ref().unwrap().borrow()[i];
                            app.timezone_index = i;
                            app.selected_timezone = app.timezones[i].clone();
                        } else {
                            app.disk_index = i;
                        }
                        drop(app);
                        ui.advance(if zones {
                            Screen::Account
                        } else {
                            Screen::Summary
                        });
                    });
                }
            }
            Screen::Account | Screen::Hostname => {
                let account = page == Screen::Account;
                let fields = if account {
                    vec![
                        ("ユーザー名", &app.username),
                        ("パスワード", &app.password),
                        ("パスワードの確認", &app.password_confirmation),
                    ]
                } else {
                    vec![("PCの名前", &app.hostname)]
                };
                let mut entries = Vec::new();
                let joined = Box::new(Horizontal, 0);
                for (i, (title, value)) in fields.into_iter().enumerate() {
                    let e = Entry::new();
                    name(&e, title);
                    e.set_visibility(i == 0);
                    e.set_text(value);
                    let field = Box::new(Vertical, if self.wide { 6 } else { 4 });
                    // Reserve the same label line without repeating the PC name heading.
                    field.add(&label(if account { title } else { " " }, "small"));
                    if !account || i == 2 {
                        e.style_context().add_class("joined");
                        joined.pack_start(&e, true, true, 0);
                        field.add(&joined);
                    } else {
                        field.add(&e);
                    }
                    self.body.add(&field);
                    let weak = Rc::downgrade(self);
                    e.connect_changed(move |e| {
                        let Some(ui) = weak.upgrade() else { return };
                        if e.style_context().has_class("invalid") {
                            e.style_context().remove_class("invalid");
                            ui.error.set_text("");
                        }
                        let mut app = ui.app.borrow_mut();
                        let target = match (account, i) {
                            (false, _) => &mut app.hostname,
                            (_, 0) => &mut app.username,
                            (_, 1) => &mut app.password,
                            _ => &mut app.password_confirmation,
                        };
                        *target = e.text().to_string();
                    });
                    entries.push(e);
                }
                focus = Some(entries[0].clone().upcast());
                for pair in entries.windows(2) {
                    let next = pair[1].clone();
                    pair[0].connect_activate(move |_| next.grab_focus());
                }
                let submit = button("→","arrow",self.action({
                    let entries = entries.clone();
                    move |ui| {
                        for entry in &entries {
                            entry.style_context().remove_class("invalid");
                        }
                        let mut app = ui.app.borrow_mut();
                        app.notice = None;
                        if account {
                            app.account_field = AccountField::ConfirmPassword;
                            app.advance_account();
                            if app.notice.is_some() {
                                let field = app.account_field;
                                drop(app);
                                let message = match field {
                                    AccountField::Username => "英小文字・数字・_・- が使えます。先頭は英小文字か「_」。",
                                    AccountField::Password => "パスワードを入力してください（: は使用不可）。",
                                    AccountField::ConfirmPassword => {
                                        entries[2].set_text("");
                                        "パスワードが一致しません。"
                                    }
                                };
                                ui.error.set_text(message);
                                entries[field as usize].style_context().add_class("invalid");
                                entries[field as usize].grab_focus();
                                return;
                            }
                        } else if !valid_hostname(&app.hostname) {
                            ui.error.set_text("英小文字・数字・ハイフンで1〜63文字。両端は英数字。");
                            entries[0].style_context().add_class("invalid");
                            entries[0].grab_focus();
                            return;
                        }
                        drop(app);
                        ui.advance(if account {Screen::Hostname} else {Screen::Disk});
                    }
                }));
                name(
                    &submit,
                    if account {
                        "アカウントを確定"
                    } else {
                        "PCの名前を確定"
                    },
                );
                let weak = submit.downgrade();
                entries.last().unwrap().connect_activate(move |_| {
                    if let Some(b) = weak.upgrade() {
                        b.emit_clicked()
                    }
                });
                joined.pack_end(&submit, false, false, 0);
            }
            Screen::Summary => {
                app.recheck();
                let disk = &app.disks[app.disk_index];
                let target = format!("{}    {}    {}", disk.path, disk.size_label(), disk.model);
                let details = Box::new(Vertical, if self.wide { 4 } else { 0 });
                for (key, value, screen) in [
                    ("地域", city(&app.selected_timezone), Screen::Timezone),
                    ("ユーザー", app.username.as_str(), Screen::Account),
                    ("PC名", app.hostname.as_str(), Screen::Hostname),
                    ("ディスク", target.trim_end(), Screen::Disk),
                ] {
                    let edit = Button::new();
                    edit.style_context().add_class("edit");
                    let change = self.action(move |ui| {
                        ui.edit(screen);
                    });
                    edit.connect_clicked(move |_| change());
                    let row = Box::new(Horizontal, 12);
                    let title = label(key, "small");
                    title.set_size_request(if self.wide { 110 } else { 82 }, -1);
                    row.add(&title);
                    let text = label(value, "summary");
                    text.set_line_wrap_mode(gtk::pango::WrapMode::WordChar);
                    row.pack_start(&text, true, true, 0);
                    row.add(&label("›", "chevron"));
                    edit.add(&row);
                    name(&edit, &format!("{key} {value} を変更"));
                    details.add(&edit);
                }
                self.body.add(&details);
                if !app.uefi {
                    self.body
                        .add(&label("UEFI で再起動してください。", "warning"));
                }
                if let Err(msg) = app.disk_check {
                    self.body.add(&label(disk_hint(msg), "warning"));
                }
                self.network.hide();
                self.body.add(&self.network);
                let check = button(
                    "再確認",
                    "choice",
                    self.action(|ui| ui.show(Screen::Summary)),
                );
                footer.pack_end(&check, false, false, 0);
                focus = Some(check.upcast());
            }
            Screen::Welcome => unreachable!(),
        }
        if page == Screen::Summary {
            self.error.set_text(ERASE_WARNING);
        }
        if footer.children().is_empty() {
            footer.hide();
        } else {
            footer.show_all();
        }
        self.body.show_all();
        if let Some(w) = focus {
            w.grab_focus();
        }
    }

    fn poll(&self) {
        let mut app = self.app.borrow_mut();
        let mut child = self.settings.borrow_mut();
        if let Some(process) = child.as_mut() {
            match process.try_wait() {
                Ok(None) => return,
                result => {
                    if app.screen == Screen::Network
                        && !matches!(result, Ok(Some(s)) if s.success())
                    {
                        self.error
                            .set_text("接続設定を開けません。再試行してください。");
                    }
                    *child = None;
                    app.refresh_network();
                }
            }
        }
        if !matches!(app.screen, Screen::Network | Screen::Summary) {
            return;
        }
        if !app.network_checking {
            if Instant::now() >= self.next_check.get()
                && (app.screen == Screen::Network || !app.network_connected)
            {
                app.refresh_network();
            }
            return;
        }
        app.update_network_check();
        if app.network_checking {
            return;
        }
        self.next_check
            .set(Instant::now() + Duration::from_secs(if app.network_connected { 30 } else { 8 }));
        if app.screen == Screen::Network {
            let (status, action) = if app.network_connected {
                ("接続済み", "この接続を使う →")
            } else {
                ("接続を確認できません", "オフラインで進む →")
            };
            self.status.set_text(status);
            self.current.set_label(action);
        } else {
            self.network.set_visible(!app.network_connected);
        }
    }
}

pub fn run() -> io::Result<()> {
    gtk::init().map_err(io::Error::other)?;
    let css = gtk::CssProvider::new();
    css.load_from_data(CSS.as_bytes())
        .map_err(io::Error::other)?;
    let window = Window::new(gtk::WindowType::Toplevel);
    window.set_title("Yohaku Linux");
    gtk::StyleContext::add_provider_for_screen(
        &gdk::Screen::default().unwrap(),
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    // Cage uses the whole output. Keep the header separate from the form.
    let (width, height) = gdk::Display::default()
        .and_then(|display| display.monitor(0))
        .map(|monitor| monitor.geometry())
        .map(|rect| (rect.width(), rect.height()))
        .unwrap_or((640, 480));
    let compact = height < 640;
    let wide = width >= 1024 && height >= 760;
    let root = Box::new(
        Vertical,
        if compact {
            8
        } else if wide {
            24
        } else {
            16
        },
    );
    if compact {
        root.style_context().add_class("compact");
    } else if wide {
        root.style_context().add_class("wide");
    }
    let side = (width / 14).clamp(20, 144);
    let edge = if compact { 12 } else { height / 22 };
    root.set_margin_start(side);
    root.set_margin_end(side);
    root.set_margin_top(edge);
    root.set_margin_bottom(edge);
    let scroll = ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
    scroll.add(&root);

    let header = Box::new(Horizontal, 8);
    let logo = Pixbuf::from_read(&include_bytes!("../logo.png")[..]).map_err(io::Error::other)?;
    let size = if compact {
        44
    } else if wide {
        80
    } else {
        64
    };
    header.add(&gtk::Image::from_pixbuf(
        logo.scale_simple(size, size, InterpType::Hyper).as_ref(),
    ));
    header.add(&label("Yohaku Linux", "brand"));
    header.add(&label("プレビュー", "small"));
    let ui = Rc::new(Ui {
        app: RefCell::new(App::new()),
        editing: RefCell::new(None),
        all_zones: Cell::new(false),
        next_check: Cell::new(Instant::now()),
        body: Box::new(
            Vertical,
            if compact {
                4
            } else if wide {
                24
            } else {
                10
            },
        ),
        footer: Box::new(Horizontal, 8),
        wide,
        heading: label("", "title"),
        status: label("", "small"),
        progress: label("", "small"),
        network: Box::new(Horizontal, 8),
        current: Button::new(),
        settings: RefCell::new(None),
        error: label("", "warning"),
    });
    ui.network
        .pack_start(&label("接続を確認できません", "small"), true, true, 0);
    ui.network.add(&button(
        "接続設定",
        "edit",
        ui.action(|ui| ui.edit(Screen::Network)),
    ));
    ui.network.show_all();
    ui.network.set_no_show_all(true);
    header.pack_end(&ui.progress, false, false, 0);
    root.add(&header);
    let content = Box::new(Vertical, if compact { 6 } else { 14 });
    if wide {
        // The heading, fields and actions share one column, with spare space outside.
        let available = width - 2 * side;
        let spare = available - (width / 2).min(670);
        let origin = (available - (width * 9 / 16).min(760)) / 3;
        content.set_margin_start(origin);
        content.set_margin_end(spare - origin);
        content.set_margin_top((height - 700).clamp(52, 144));
    } else {
        content.set_margin_top(if compact { 24 } else { 32 });
    }
    // Use the same baseline for feedback even on pages with only one field.
    ui.body.set_size_request(
        -1,
        if wide {
            330
        } else if compact {
            230
        } else {
            280
        },
    );
    ui.error.style_context().add_class("notice");
    ui.error
        .connect_label_notify(|w| w.set_opacity(if w.text().is_empty() { 0. } else { 1. }));
    ui.error.set_opacity(0.);
    let title = Box::new(Horizontal, 12);
    title.add(&ui.heading);
    title.pack_end(&ui.status, false, false, 0);
    content.add(&title);
    content.add(&ui.body);
    content.add(&ui.error);
    content.add(&ui.footer);
    root.add(&content);
    let weak = Rc::downgrade(&ui);
    ui.current.connect_clicked(move |_| {
        if let Some(ui) = weak.upgrade() {
            ui.advance(Screen::Timezone);
        }
    });
    // The welcome page is outside the six settings steps.
    let splash = gtk::EventBox::new();
    splash.style_context().add_class("welcome");
    splash.add_events(gdk::EventMask::BUTTON_PRESS_MASK);
    let intro = Box::new(Vertical, if compact { 12 } else { 20 });
    intro.set_halign(gtk::Align::Center);
    intro.set_valign(gtk::Align::Center);
    let mark = if compact { 128 } else { 192 };
    intro.add(&gtk::Image::from_pixbuf(
        logo.scale_simple(mark, mark, InterpType::Hyper).as_ref(),
    ));
    let greeting = label("Yohaku Linuxへようこそ", "title");
    greeting.set_xalign(0.5);
    greeting.set_line_wrap(false);
    if wide {
        intro.style_context().add_class("wide");
    }
    if compact {
        intro.style_context().add_class("compact");
    }
    intro.add(&greeting);
    splash.add(&intro);
    window.add(&splash);

    // All input paths share one transition. A late timeout cannot reset the form.
    let start = {
        let window = window.downgrade();
        let ui = ui.clone();
        Rc::new(move || {
            let Some(window) = window.upgrade() else {
                return;
            };
            if ui.app.borrow().screen != Screen::Welcome {
                return;
            }
            if let Some(child) = window.child() {
                window.remove(&child);
            }
            window.add(&scroll);
            scroll.show_all();
            ui.show(Screen::Network);
            // Let the second press of a double click pass before enabling controls.
            ui.body.set_sensitive(false);
            let ui = ui.clone();
            glib::timeout_add_local_once(Duration::from_millis(350), move || {
                ui.body.set_sensitive(true);
                ui.current.grab_focus();
            });
        })
    };
    let click = start.clone();
    splash.connect_button_press_event(move |_, event| {
        if event.button() == 1 {
            click();
        }
        glib::Propagation::Stop
    });
    let held = Rc::new(Cell::new(false));
    let release = held.clone();
    let enter = |key| {
        matches!(
            key,
            gdk::keys::constants::Return | gdk::keys::constants::KP_Enter
        )
    };
    window.connect_key_release_event(move |_, event| {
        if enter(event.keyval()) && release.replace(false) {
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    let keys = ui.clone();
    let skip = start.clone();
    window.connect_key_press_event(move |_, event| {
        if enter(event.keyval()) && (held.get() || keys.app.borrow().screen == Screen::Welcome) {
            held.set(true);
            skip();
            return glib::Propagation::Stop;
        }
        if event.keyval() == gdk::keys::constants::Escape {
            keys.back();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.connect_destroy(|_| gtk::main_quit());
    window.fullscreen();
    window.show_all();
    glib::timeout_add_local_once(Duration::from_secs(3), move || start());
    glib::timeout_add_local(Duration::from_millis(100), move || {
        ui.poll();
        glib::ControlFlow::Continue
    });
    gtk::main();
    Ok(())
}

#[test]
fn unavailable_disk_uses_gui_navigation() {
    let hint = disk_hint(super::DISK_UNAVAILABLE);
    assert!(hint.contains("Esc で一覧を更新"));
    assert!(previous(Screen::Summary) == Screen::Disk);
    for error in [super::DISK_UNAVAILABLE, super::UNKNOWN, super::CHANGED] {
        assert!(!disk_hint(error).contains(" R "));
    }
}

#[test]
fn back_stops_at_network() {
    let mut page = Screen::Summary;
    for expected in [
        Screen::Disk,
        Screen::Hostname,
        Screen::Account,
        Screen::Timezone,
        Screen::Network,
        Screen::Network,
    ] {
        page = previous(page);
        assert!(page == expected);
    }
}

#[test]
fn zone_search_preserves_source_indices() {
    let zones = ["Asia/Tokyo", "America/New_York", "Europe/London", "Etc/UTC"].map(String::from);
    assert_eq!(zone_indices(&zones, 0, "日本"), vec![0]);
    assert_eq!(zone_indices(&zones, 0, "東京"), vec![0]);
    assert_eq!(zone_indices(&zones, 0, " new york "), vec![1]);
    assert_eq!(zone_indices(&zones, 1, "EUROPE/lONdon"), vec![2]);
    assert!(zone_indices(&zones, 1, "xyzzy").is_empty());
    assert_eq!(zone_indices(&zones, 2, ""), vec![2, 0, 1, 3]);
    if option_env!("YOHAKU_CITIES").is_some() {
        assert_eq!(zone_indices(&zones, 1, "ロンドン"), vec![2]);
        assert_eq!(city("America/New_York"), "ニューヨーク");
        let aliases = ["Europe/Belfast", "Europe/London", "GB"].map(String::from);
        assert_eq!(zone_indices(&aliases, 0, "ロンドン"), vec![1]);
        assert_eq!(zone_indices(&aliases, 0, "belfast"), vec![0]);
    }
}

#[test]
fn device_labels_and_cancelled_edits() {
    let disk = |path: &str, model: &str| super::Disk {
        path: path.into(),
        model: model.into(),
        sequence: 1,
        bytes: 40 << 30,
    };
    let mut app = App::with_choices(vec!["Asia/Tokyo".into()], vec![disk("/dev/vda", "SSD")]);
    assert!(!show_path(&app.disks[0], &app.disks));
    app.disks.push(disk("/dev/vdb", "SSD"));
    app.disks.push(disk("/dev/vdc", ""));
    assert!(app.disks.iter().all(|d| show_path(d, &app.disks)));
    app.disk_index = 1;
    let edit = Edit::start(&mut app, Screen::Disk);
    app.disk_index = 0;
    edit.cancel(&mut app);
    assert_eq!(app.disks[app.disk_index].path, "/dev/vdb");
    app.hostname = "luna".into();
    let edit = Edit::start(&mut app, Screen::Hostname);
    app.hostname = "invalid-".into();
    edit.cancel(&mut app);
    assert_eq!(app.hostname, "luna");
}
