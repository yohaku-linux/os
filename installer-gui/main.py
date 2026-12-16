#!/usr/bin/env python3
"""GTK4 prototype for the Yohaku Linux live installer.

This prototype only reads device/timezone information. It does not change
system settings, partition disks, or invoke the installer.
"""

from __future__ import annotations

import json
import subprocess
import sys
from dataclasses import dataclass
from typing import Any

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import Gdk, Gtk


MIN_DISK_BYTES = 20 * 1024 * 1024 * 1024

CSS = """
window {
  background: #f6faff;
  color: #16314d;
  font-family: "Noto Sans CJK JP", "Noto Sans", sans-serif;
}
.app-shell {
  background: #f6faff;
}
.brand {
  font-size: 20px;
  font-weight: 800;
  letter-spacing: 0.10em;
}
.brand-accent {
  color: #2369cf;
}
.header-step {
  color: #5b7794;
  font-size: 13px;
  font-weight: 600;
}
.progress-track {
  min-height: 4px;
  min-width: 54px;
  border-radius: 99px;
  background: #dce8f5;
}
.progress-track.active {
  background: #2369cf;
}
.content-panel {
  background: #ffffff;
  border: 1px solid #dce8f5;
  border-radius: 18px;
  padding: 34px;
}
.hero-panel {
  background: transparent;
  border: none;
  padding: 20px;
}
.eyebrow {
  color: #2369cf;
  font-size: 12px;
  font-weight: 700;
  letter-spacing: 0.16em;
}
.hero-title {
  color: #16314d;
  font-size: 36px;
  font-weight: 750;
}
.page-title {
  color: #16314d;
  font-size: 28px;
  font-weight: 700;
}
.page-description {
  color: #5b7794;
  font-size: 15px;
}
.muted {
  color: #6f879f;
  font-size: 13px;
}
.list-panel {
  background: #fbfdff;
  border: 1px solid #dce8f5;
  border-radius: 13px;
  padding: 8px;
}
.choice-list {
  background: transparent;
}
.choice-row {
  background: #ffffff;
  border: 1px solid transparent;
  border-radius: 9px;
  margin: 3px;
  padding: 9px 12px;
}
.choice-row:selected {
  background: #e5f1ff;
  border: 1px solid #8db9ed;
}
.choice-row:selected label {
  color: #174f96;
  font-weight: 700;
}
.device-name {
  color: #16314d;
  font-size: 15px;
  font-weight: 700;
}
.device-detail {
  color: #6f879f;
  font-size: 13px;
}
.device-size {
  color: #2369cf;
  font-size: 14px;
  font-weight: 700;
}
button {
  min-height: 42px;
  border-radius: 10px;
  padding: 8px 20px;
  font-size: 14px;
  font-weight: 650;
}
button.primary {
  background: #2369cf;
  color: #ffffff;
  border: 1px solid #2369cf;
}
button.primary:hover {
  background: #1d5bb3;
}
button.primary:disabled {
  background: #b8cbe2;
  border-color: #b8cbe2;
  color: #f6faff;
}
button.secondary {
  background: #ffffff;
  color: #31516f;
  border: 1px solid #d5e2f0;
}
.notice {
  color: #6c829a;
  background: #f1f6fc;
  border: 1px solid #e1eaf4;
  border-radius: 9px;
  padding: 11px 14px;
  font-size: 13px;
}
.success {
  color: #1b6b56;
  background: #edf8f3;
  border: 1px solid #ccebdd;
  border-radius: 9px;
  padding: 11px 14px;
  font-size: 13px;
}
"""


@dataclass(frozen=True)
class Disk:
    path: str
    size_bytes: int
    model: str

    @property
    def size_label(self) -> str:
        return f"{self.size_bytes / (1024 ** 3):.0f} GiB"


def run_command(*args: str) -> str | None:
    try:
        result = subprocess.run(
            args,
            check=True,
            capture_output=True,
            text=True,
            timeout=10,
        )
    except (OSError, subprocess.SubprocessError):
        return None
    return result.stdout


def load_timezones() -> list[str]:
    output = run_command("timedatectl", "list-timezones")
    if output is None:
        return []
    timezones = [line.strip() for line in output.splitlines() if line.strip()]
    if "Asia/Tokyo" in timezones:
        timezones.remove("Asia/Tokyo")
        timezones.insert(0, "Asia/Tokyo")
    return timezones


def _is_true(value: Any) -> bool:
    return value is True or value == 1 or str(value).lower() in {"1", "true", "yes"}


def load_disks() -> list[Disk]:
    output = run_command(
        "lsblk",
        "--json",
        "--bytes",
        "--nodeps",
        "--paths",
        "--output",
        "NAME,SIZE,MODEL,TYPE,RM,TRAN",
    )
    if output is None:
        return []

    try:
        devices = json.loads(output).get("blockdevices", [])
    except (json.JSONDecodeError, AttributeError):
        return []

    disks: list[Disk] = []
    for item in devices:
        if item.get("type") != "disk":
            continue
        if _is_true(item.get("rm")):
            continue
        if str(item.get("tran") or "").lower() == "usb":
            continue
        try:
            size = int(item.get("size") or 0)
        except (TypeError, ValueError):
            continue
        if size < MIN_DISK_BYTES:
            continue
        path = str(item.get("name") or "")
        if not path:
            continue
        disks.append(Disk(path, size, str(item.get("model") or "").strip()))
    return disks


def label(text: str, css_class: str | None = None) -> Gtk.Label:
    widget = Gtk.Label(label=text)
    widget.set_xalign(0)
    if css_class:
        widget.add_css_class(css_class)
    return widget


class InstallerWindow:
    def __init__(self, application: Gtk.Application):
        self.application = application
        self.window = Gtk.ApplicationWindow(application=application)
        self.window.set_title("Yohaku Linux Installer")
        self.window.set_default_size(1280, 800)
        self.window.fullscreen()

        self.timezones = load_timezones()
        self.disks = load_disks()
        self.selected_timezone = self.timezones[0] if self.timezones else None
        self.selected_disk: Disk | None = None
        self.current_page = 0

        self.root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        self.root.add_css_class("app-shell")
        self.window.set_child(self.root)

        self.header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=16)
        self.header.set_margin_top(28)
        self.header.set_margin_start(42)
        self.header.set_margin_end(42)
        self.header.set_margin_bottom(14)
        self.root.append(self.header)

        self.brand = Gtk.Label()
        self.brand.set_markup(
            '<span weight="bold" letter_spacing="1500">YOHAKU</span>'
            '<span foreground="#2369cf" weight="bold" letter_spacing="1200">  LINUX</span>'
        )
        self.brand.set_xalign(0)
        self.brand.add_css_class("brand")
        self.header.append(self.brand)

        spacer = Gtk.Box()
        spacer.set_hexpand(True)
        self.header.append(spacer)

        self.header_step = label("01 / 03  ようこそ", "header-step")
        self.header.append(self.header_step)

        self.progress = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=7)
        self.progress.set_margin_start(42)
        self.progress.set_margin_end(42)
        self.root.append(self.progress)

        self.stack = Gtk.Stack()
        self.stack.set_transition_type(Gtk.StackTransitionType.CROSSFADE)
        self.stack.set_transition_duration(160)
        self.stack.set_hexpand(True)
        self.stack.set_vexpand(True)
        self.stack.set_margin_start(36)
        self.stack.set_margin_end(36)
        self.root.append(self.stack)

        self.footer = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        self.footer.set_margin_start(42)
        self.footer.set_margin_end(42)
        self.footer.set_margin_top(14)
        self.footer.set_margin_bottom(28)
        self.root.append(self.footer)

        self.back_button = Gtk.Button(label="戻る")
        self.back_button.add_css_class("secondary")
        self.back_button.connect("clicked", self.go_back)
        self.footer.append(self.back_button)

        footer_spacer = Gtk.Box()
        footer_spacer.set_hexpand(True)
        self.footer.append(footer_spacer)

        self.next_button = Gtk.Button(label="セットアップを開始")
        self.next_button.add_css_class("primary")
        self.next_button.set_can_default(True)
        self.next_button.connect("clicked", self.go_next)
        self.footer.append(self.next_button)

        self.build_welcome_page()
        self.build_timezone_page()
        self.build_disk_page()
        self.update_page_state()
        self.window.present()
        self.next_button.grab_default()

        key_controller = Gtk.EventControllerKey()
        key_controller.connect("key-pressed", self.on_key_pressed)
        self.window.add_controller(key_controller)

    def build_page_shell(
        self,
        title_text: str,
        description_text: str,
        panel_class: str = "content-panel",
    ) -> tuple[Gtk.Box, Gtk.Box]:
        page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=20)
        page.set_halign(Gtk.Align.CENTER)
        page.set_valign(Gtk.Align.CENTER)
        page.set_hexpand(True)
        page.set_margin_top(24)
        page.set_margin_bottom(24)

        panel = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=18)
        panel.add_css_class(panel_class)
        panel.set_size_request(760, -1)
        page.append(panel)

        heading = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=7)
        heading.append(label(title_text, "page-title"))
        heading.append(label(description_text, "page-description"))
        panel.append(heading)
        return page, panel

    def build_welcome_page(self) -> None:
        page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=20)
        page.set_halign(Gtk.Align.CENTER)
        page.set_valign(Gtk.Align.CENTER)
        page.set_hexpand(True)
        page.set_margin_top(30)
        page.set_margin_bottom(30)

        hero = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=18)
        hero.set_halign(Gtk.Align.CENTER)
        hero.set_valign(Gtk.Align.CENTER)
        hero.add_css_class("hero-panel")
        page.append(hero)

        eyebrow = Gtk.Label(label="WELCOME TO YOHAKU LINUX")
        eyebrow.add_css_class("eyebrow")
        hero.append(eyebrow)

        headline = Gtk.Label(label="余白から、はじめよう。")
        headline.add_css_class("hero-title")
        hero.append(headline)

        description = Gtk.Label(label="このPCにYohaku Linuxをインストールします。")
        description.add_css_class("page-description")
        hero.append(description)

        self.stack.add_named(page, "welcome")

    def build_timezone_page(self) -> None:
        page, panel = self.build_page_shell(
            "タイムゾーン",
            "このPCで使用する地域を選択してください。",
        )

        list_frame = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        list_frame.add_css_class("list-panel")
        panel.append(list_frame)

        if not self.timezones:
            list_frame.append(
                label("タイムゾーン一覧を読み込めませんでした。", "muted")
            )
            self.timezone_list = None
        else:
            self.timezone_list = Gtk.ListBox()
            self.timezone_list.add_css_class("choice-list")
            self.timezone_list.set_selection_mode(Gtk.SelectionMode.SINGLE)
            self.timezone_list.set_activate_on_single_click(True)
            self.timezone_list.connect("row-selected", self.on_timezone_selected)

            for timezone in self.timezones:
                row = Gtk.ListBoxRow()
                row.add_css_class("choice-row")
                row.set_child(label(timezone))
                self.timezone_list.append(row)

            scroller = Gtk.ScrolledWindow()
            scroller.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
            scroller.set_min_content_height(370)
            scroller.set_max_content_height(420)
            scroller.set_child(self.timezone_list)
            list_frame.append(scroller)
            self.timezone_list.select_row(self.timezone_list.get_row_at_index(0))

        self.timezone_hint = label(
            "選択したタイムゾーンは、この試作では画面上で保持します。", "muted"
        )
        panel.append(self.timezone_hint)
        self.stack.add_named(page, "timezone")

    def build_disk_page(self) -> None:
        page, panel = self.build_page_shell(
            "インストール先",
            "Yohaku Linuxをインストールするディスクを選択してください。",
        )

        device_header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        device_header.set_margin_start(12)
        device_header.set_margin_end(12)
        device_header.append(label("デバイス", "muted"))
        size_header = label("容量", "muted")
        size_header.set_xalign(1)
        size_header.set_size_request(100, -1)
        device_header.append(size_header)
        panel.append(device_header)

        list_frame = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=0)
        list_frame.add_css_class("list-panel")
        panel.append(list_frame)

        self.disk_list = Gtk.ListBox()
        self.disk_list.add_css_class("choice-list")
        self.disk_list.set_selection_mode(Gtk.SelectionMode.SINGLE)
        self.disk_list.connect("row-selected", self.on_disk_selected)

        if not self.disks:
            empty = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
            empty.set_halign(Gtk.Align.CENTER)
            empty.set_valign(Gtk.Align.CENTER)
            empty.set_margin_top(48)
            empty.set_margin_bottom(48)
            empty.append(label("対象となるディスクが見つかりません。", "device-name"))
            empty.append(label("20 GiB以上の内蔵ディスクを表示します。", "muted"))
            list_frame.append(empty)
        else:
            for disk in self.disks:
                row = Gtk.ListBoxRow()
                row.add_css_class("choice-row")
                row_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=16)
                row_box.set_margin_top(3)
                row_box.set_margin_bottom(3)

                details = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3)
                details.set_hexpand(True)
                details.append(label(disk.path, "device-name"))
                details.append(label(disk.model or "モデル名なし", "device-detail"))
                row_box.append(details)

                size = label(disk.size_label, "device-size")
                size.set_xalign(1)
                size.set_size_request(100, -1)
                row_box.append(size)
                row.set_child(row_box)
                self.disk_list.append(row)

            scroller = Gtk.ScrolledWindow()
            scroller.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
            scroller.set_min_content_height(290)
            scroller.set_max_content_height(360)
            scroller.set_child(self.disk_list)
            list_frame.append(scroller)

        self.disk_notice = Gtk.Label(
            label="この試作ではディスク情報の表示と選択のみ行います。インストールや書き込みは行いません。"
        )
        self.disk_notice.set_wrap(True)
        self.disk_notice.set_xalign(0)
        self.disk_notice.add_css_class("notice")
        panel.append(self.disk_notice)

        self.stack.add_named(page, "disk")

    def on_timezone_selected(
        self, _list_box: Gtk.ListBox, row: Gtk.ListBoxRow | None
    ) -> None:
        if row is not None and 0 <= row.get_index() < len(self.timezones):
            self.selected_timezone = self.timezones[row.get_index()]

    def on_disk_selected(
        self, _list_box: Gtk.ListBox, row: Gtk.ListBoxRow | None
    ) -> None:
        self.selected_disk = None
        if row is not None and 0 <= row.get_index() < len(self.disks):
            self.selected_disk = self.disks[row.get_index()]
        self.next_button.set_sensitive(self.selected_disk is not None)

    def update_page_state(self) -> None:
        names = ["welcome", "timezone", "disk"]
        labels = ["ようこそ", "タイムゾーン", "ディスク選択"]
        self.stack.set_visible_child_name(names[self.current_page])
        self.header_step.set_text(
            f"{self.current_page + 1:02d} / 03  {labels[self.current_page]}"
        )

        while child := self.progress.get_first_child():
            self.progress.remove(child)
        for index in range(3):
            segment = Gtk.Box()
            segment.add_css_class("progress-track")
            if index <= self.current_page:
                segment.add_css_class("active")
            self.progress.append(segment)

        self.back_button.set_visible(self.current_page > 0)
        if self.current_page == 0:
            self.next_button.set_label("セットアップを開始")
            self.next_button.set_sensitive(True)
        elif self.current_page == 1:
            self.next_button.set_label("次へ")
            self.next_button.set_sensitive(self.selected_timezone is not None)
        else:
            self.next_button.set_label("選択内容を確認")
            self.next_button.set_sensitive(self.selected_disk is not None)

    def go_back(self, _button: Gtk.Button) -> None:
        if self.current_page > 0:
            self.current_page -= 1
            self.update_page_state()

    def go_next(self, _button: Gtk.Button) -> None:
        if self.current_page < 2:
            if self.current_page == 1 and self.selected_timezone is None:
                return
            self.current_page += 1
            self.update_page_state()
            return

        if self.selected_disk is not None:
            message = (
                f"{self.selected_disk.path}（{self.selected_disk.size_label}）を選択しました。"
                "この試作では、まだインストール処理は実行されません。"
            )
            self.disk_notice.set_text(message)
            self.disk_notice.remove_css_class("notice")
            self.disk_notice.add_css_class("success")
            self.next_button.set_label("選択済み")

    def on_key_pressed(
        self,
        _controller: Gtk.EventControllerKey,
        keyval: int,
        _keycode: int,
        _state: Gdk.ModifierType,
    ) -> bool:
        if keyval == Gdk.KEY_Escape and self.current_page > 0:
            self.go_back(self.back_button)
            return True
        return False


class InstallerApplication(Gtk.Application):
    def __init__(self) -> None:
        super().__init__(application_id="org.yohaku.Installer")
        self.installer_window: InstallerWindow | None = None

    def do_startup(self) -> None:
        Gtk.Application.do_startup(self)
        install_css()

    def do_activate(self) -> None:
        if self.installer_window is None:
            self.installer_window = InstallerWindow(self)
        self.installer_window.window.present()


def install_css() -> None:
    display = Gdk.Display.get_default()
    if display is None:
        return
    provider = Gtk.CssProvider()
    provider.load_from_data(CSS.encode("utf-8"))
    Gtk.StyleContext.add_provider_for_display(
        display, provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
    )


def main() -> int:
    application = InstallerApplication()
    return application.run(sys.argv)


if __name__ == "__main__":
    raise SystemExit(main())
