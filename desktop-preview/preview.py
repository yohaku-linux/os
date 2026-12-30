"""Launch inside an existing offline test sandbox, never on a live desktop."""
import os
from pathlib import Path
import socket
import stat
import sys
import tempfile


def prepare(base, app):
    if (socket.if_nameindex() != [(1, "lo")] or base.resolve() != base
            or base.stat().st_uid != os.getuid() or stat.S_IMODE(base.stat().st_mode) != 0o700):
        raise RuntimeError("private offline sandbox required")
    parent = base / os.environ["WAYLAND_DISPLAY"]
    if parent.parent != base or parent.resolve() != parent or not parent.is_socket():
        raise RuntimeError("expected a synthetic parent in the private runtime directory")
    if not app.is_absolute() or not app.is_file() or not os.access(app, os.X_OK):
        raise RuntimeError("supply an absolute Home executable path")
    root = Path(tempfile.mkdtemp(prefix="ipc-", dir=base))
    return dict(XDG_RUNTIME_DIR=str(root), WAYLAND_DISPLAY=str(parent),
                YOHAKU_HOME=str(app), YOHAKU_DESKTOP_SOCKET=str(root / "home.sock"),
                ORCA_BACKGROUND_LAUNCH="1", GDK_BACKEND="wayland")


if __name__ == "__main__":
    os.umask(0o077)
    os.environ.update(prepare(Path(os.environ["XDG_RUNTIME_DIR"]), Path(sys.argv[1])))
    os.chdir(Path(__file__).resolve().parent)
    os.execlp("niri", "niri", "--config", str(Path.cwd() / "preview.kdl"))
