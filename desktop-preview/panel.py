import os
import subprocess
from owned import Owned
import socket
import sys
import threading
from bridge import session, rpc, desktop, home

root = session()
control = str(root / "show.sock")
server = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
if sys.argv[1:] == ["show"]:
    server.sendto(b"show", control)
    sys.exit()
os.umask(0o077)
server.setblocking(False)

import gi
gi.require_version("Gtk", "3.0")
gi.require_version("GtkLayerShell", "0.1")
from gi.repository import Gtk, Gdk, GLib, Pango, GtkLayerShell as Layer

css = Gtk.CssProvider()
css.load_from_data(b"""
window { background: transparent; }
#overlay { background: linear-gradient(to top, rgba(5,21,42,.79), rgba(8,22,42,.35)); }
label { color: white; font-size: 17px; text-shadow: 0 1px 3px #102339; }
entry { border-radius: 32px; padding: 11px 21px; color: white;
  background: rgba(54,87,116,.85); border: 1px solid rgba(255,255,255,.88);
  box-shadow: inset 0 0 12px rgba(200,238,255,.45); font-size: 17px; }
entry placeholder { color: #f3faff; }
""")
Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(), css, 800)


def async_call(fn, done):
    def run():
        try:
            value = fn()
        except Exception:
            value = None
        GLib.idle_add(done, value)
    threading.Thread(target=run, daemon=True).start()


class Panel:
    window = None
    mode = "hidden"
    empty = False
    pending = False
    checking = False
    busy = False
    draft = ""
    question = ""
    answer = ""
    identity = None
    connected = False

    def display(self, mode):
        if mode == self.mode:
            return
        if self.window:
            self.draft = self.entry.get_text()
            self.window.destroy()
            self.window = None
        self.mode = mode
        if mode == "hidden":
            return
        overlay = mode == "overlay"
        win = self.window = Gtk.Window()
        win.set_name(mode)
        win.set_visual(win.get_screen().get_rgba_visual())
        Layer.init_for_window(win)
        Layer.set_namespace(win, "yohaku-" + mode)
        Layer.set_layer(win, Layer.Layer.OVERLAY if overlay else Layer.Layer.BOTTOM)
        Layer.set_keyboard_mode(win, Layer.KeyboardMode.EXCLUSIVE if overlay
                                else Layer.KeyboardMode.NONE)
        Layer.set_exclusive_zone(win, -1)
        for edge in (Layer.Edge.TOP, Layer.Edge.LEFT, Layer.Edge.RIGHT, Layer.Edge.BOTTOM):
            Layer.set_anchor(win, edge, overlay or edge == Layer.Edge.BOTTOM)
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=15)
        box.set_valign(Gtk.Align.END)
        box.set_halign(Gtk.Align.CENTER)
        screen = win.get_screen()
        box.set_size_request(min(760, int(screen.get_width() * .62)), -1)
        box.set_margin_bottom(int(screen.get_height() * .11))
        win.add(box)
        if overlay:
            self.label = Gtk.Label(xalign=0)
            self.label.set_line_wrap(True)
            self.label.set_line_wrap_mode(Pango.WrapMode.WORD_CHAR)
            self.label.set_max_width_chars(48)
            self.label.set_margin_start(20)
            scroll = Gtk.ScrolledWindow()
            scroll.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
            scroll.set_propagate_natural_height(True)
            scroll.set_max_content_height(int(screen.get_height() * .56))
            scroll.add(self.label)
            box.add(scroll)
            win.connect("key-press-event", self.key)
        self.entry = Gtk.Entry()
        self.entry.set_placeholder_text("何をしますか？")
        self.entry.set_icon_from_icon_name(Gtk.EntryIconPosition.PRIMARY, "edit-find-symbolic")
        self.entry.set_max_length(4000)
        self.entry.set_text(self.draft)
        self.entry.set_position(-1)
        box.add(self.entry)
        if overlay:
            self.entry.connect("activate", self.submit)
        else:
            self.entry.connect("button-press-event", self.clicked)
        win.show_all()
        if overlay:
            self.entry.grab_focus()
            self.render()
            self.fetch()

    def clicked(self, *_):
        GLib.idle_add(self.display, "overlay")
        return True

    def key(self, _, event):
        if event.keyval != Gdk.KEY_Escape:
            return False
        self.display("desktop" if self.empty else "hidden")
        return True

    def render(self):
        if self.mode == "overlay":
            question = "○   " + self.question + "\n\n" if self.question else ""
            self.label.set_text(question + ("✧   " + self.answer if self.answer else ""))
            self.entry.set_editable(not self.pending and not self.busy and self.connected)

    def submit(self, entry):
        text = entry.get_text().strip()
        if text and not self.pending and not self.busy and self.connected:
            self.fetch(text)

    def fetch(self, text=None):
        if self.pending or self.mode != "overlay":
            return
        self.pending = True
        self.render()

        def received(reply):
            self.pending = False
            identity = (reply["botId"], reply["conversationId"]) if reply else None
            if not reply or (self.identity and self.identity != identity):
                self.connected = False
                self.busy = False
                self.answer = "接続を確認できません。Escで閉じてください。"
                if text:
                    self.answer += " 送信結果は不明です。"
            else:
                self.identity = identity
                self.connected = True
                if text:
                    self.question = text
                    self.draft = ""
                    if self.window:
                        self.entry.set_text("")
                self.busy = reply["busy"]
                self.answer = "応答を待っています…" if self.busy else reply["answer"]
                if self.busy:
                    GLib.timeout_add(600, self.fetch)
            self.render()
        async_call(lambda: home(text), received)

    def check(self):
        if not self.checking:
            self.checking = True

            def received(empty):
                self.checking = False
                self.empty = bool(empty)
                if self.mode != "overlay":
                    self.display("desktop" if self.empty else "hidden")
            async_call(lambda: desktop(rpc(os.environ["NIRI_SOCKET"], "Workspaces")
                                       ["Ok"]["Workspaces"]), received)
        return True

    def show(self, *_):
        if server.recv(32) == b"show":
            self.display("overlay")
        return True


def run():
    app = subprocess.Popen([os.environ["YOHAKU_HOME"]])
    panel = Panel()
    GLib.io_add_watch(server.fileno(), GLib.IO_IN, panel.show)
    GLib.timeout_add(450, panel.check)
    panel.check()

    def check_home():
        if app.poll() is None:
            return True
        Gtk.main_quit()
        return False

    GLib.timeout_add(500, check_home)
    Gtk.main()


owner = Owned(root, server)
try:
    run()
finally:
    owner.close()
