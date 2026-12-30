import json
import os
from pathlib import Path
import socket
import tempfile
import threading
import unittest
from unittest.mock import patch

from bridge import desktop, home, rpc, session


class Lab(unittest.TestCase):
    def test_empty(self):
        self.assertTrue(desktop([dict(is_focused=True, active_window_id=None)]))

    def test_planes(self):
        for plane in (1, 9):
            for wid in (0, 18, None):
                rows = [dict(is_focused=False, active_window_id=None),
                        dict(plane_id=plane, is_plane_active=True,
                             is_focused=True, active_window_id=wid)]
                self.assertEqual(desktop(rows), wid is None)
                rows[1]["is_plane_active"] = False
                self.assertFalse(desktop(rows))

    def test_unknown(self):
        for rows in ([], [{}], [dict(is_focused=True)], [dict(is_focused=True)] * 2):
            self.assertFalse(desktop(rows))

    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="preview-")
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name) / "home.sock"
        env = patch.dict(os.environ, XDG_RUNTIME_DIR=tmp.name,
                         NIRI_SOCKET=tmp.name + "/niri.sock", WAYLAND_DISPLAY="wayland-1",
                         YOHAKU_DESKTOP_SOCKET=str(self.path))
        env.start()
        self.addCleanup(env.stop)

    def test_isolation(self):
        with patch("socket.if_nameindex", return_value=[(1, "lo"), (2, "eth0")]):
            with self.assertRaises(RuntimeError):
                session()
        self.enterContext(patch("socket.if_nameindex", return_value=[(1, "lo")]))
        self.assertEqual(session(), self.path.parent)
        for key in ("WAYLAND_DISPLAY", "NIRI_SOCKET", "YOHAKU_DESKTOP_SOCKET"):
            with patch.dict(os.environ, {key: "/tmp/foreign"}):
                with self.assertRaises(RuntimeError):
                    session()

    def test_permissions(self):
        with socket.socket(socket.AF_UNIX) as sock:
            sock.bind(str(self.path))
            self.path.chmod(0o640)
            with self.assertRaises(PermissionError):
                home()

    def test_wire(self):
        got = []
        with socket.socket(socket.AF_UNIX) as sock:
            sock.bind(str(self.path))
            self.path.chmod(0o600)
            sock.listen()
            sock.settimeout(3)

            def serve():
                for busy in (True, False, None):
                    conn, _ = sock.accept()
                    with conn, conn.makefile("rb") as f:
                        got.append(json.loads(f.readline()))
                        reply = dict(v=1, ok=True, botId="one", conversationId="only",
                                     busy=busy, answer="" if busy else "確認済み")
                        conn.sendall(json.dumps(reply).encode() + b"\n")
            worker = threading.Thread(target=serve, daemon=True)
            worker.start()
            self.assertTrue(home("テスト\n行")["busy"])
            self.assertEqual(home()["answer"], "確認済み")
            with self.assertRaises(ValueError):
                home()
            worker.join(4)
            self.assertEqual(got, [dict(v=1, op="send", text="テスト\n行"),
                                   dict(v=1, op="state"), dict(v=1, op="state")])


if __name__ == "__main__":
    unittest.main()
