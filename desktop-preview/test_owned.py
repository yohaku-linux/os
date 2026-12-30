import os
from pathlib import Path
import socket
import sys
import tempfile
import unittest
from unittest.mock import patch

from owned import Owned
from preview import prepare


class Runtime(unittest.TestCase):
    def test_launch(self):
        with tempfile.TemporaryDirectory() as d, socket.socket(socket.AF_UNIX) as parent:
            base = Path(d)
            parent.bind(str(base / "parent"))
            with patch.dict(os.environ, WAYLAND_DISPLAY="parent"):
                with patch("socket.if_nameindex", return_value=[(1, "lo"), (2, "eth0")]):
                    with self.assertRaises(RuntimeError):
                        prepare(base, Path(sys.executable))
                with patch("socket.if_nameindex", return_value=[(1, "lo")]):
                    first = prepare(base, Path(sys.executable))
                    second = prepare(base, Path(sys.executable))
            self.assertNotEqual(first["XDG_RUNTIME_DIR"], second["XDG_RUNTIME_DIR"])
            self.assertEqual(first["WAYLAND_DISPLAY"], str(base / "parent"))
            self.assertEqual(first["YOHAKU_DESKTOP_SOCKET"], first["XDG_RUNTIME_DIR"] + "/home.sock")

    def test_socket_cleanup(self):
        for kind in ("normal", "file", "link", "live", "dup", "stale"):
            with self.subTest(kind=kind), tempfile.TemporaryDirectory() as d:
                self.check_cleanup(Path(d), kind)

    def check_cleanup(self, root, kind):
        path = root / "show.sock"
        with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as server:
            owner = Owned(root, server)
            with (server.dup() if kind == "dup" else socket.socket(
                    socket.AF_UNIX, socket.SOCK_DGRAM)) as other:
                if kind not in ("normal", "dup"):
                    path.rename(root / "old")
                    if kind == "file":
                        path.touch()
                    if kind == "link":
                        path.symlink_to("old")
                    if kind in ("live", "stale"):
                        other.bind(str(path))
                    if kind == "stale":
                        other.close()
                before = path.lstat()
                self.assertEqual(owner.close(), kind == "normal")
                if kind == "normal":
                    self.assertFalse(path.exists())
                else:
                    self.assertTrue(os.path.samestat(before, path.lstat()))
                if kind in ("live", "dup"):
                    with socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM) as client:
                        client.sendto(b"ok", str(path))
                    other.settimeout(1)
                    self.assertEqual(other.recv(2), b"ok")
