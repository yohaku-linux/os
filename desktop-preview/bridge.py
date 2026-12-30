import json
import os
from pathlib import Path
import socket
import stat



def session():
    root = Path(os.environ["XDG_RUNTIME_DIR"])
    if (not root.is_absolute() or root.resolve() != root
            or root.stat().st_uid != os.getuid()
            or stat.S_IMODE(root.stat().st_mode) != 0o700
            or os.environ.get("YOHAKU_DESKTOP_SOCKET") != str(root / "home.sock")
            or socket.if_nameindex() != [(1, "lo")]):
        raise RuntimeError("private offline preview required")
    for key in ("WAYLAND_DISPLAY", "NIRI_SOCKET", "YOHAKU_DESKTOP_SOCKET"):
        path = root / os.environ[key]
        if path.parent != root or path.resolve() != path:
            raise RuntimeError("foreign socket")
    return root


def rpc(path, request, *, app=False):
    if app:
        meta = os.lstat(path)
        if (meta.st_uid != os.getuid() or not stat.S_ISSOCK(meta.st_mode)
                or stat.S_IMODE(meta.st_mode) != 0o600):
            raise PermissionError("unsafe endpoint")
    with socket.socket(socket.AF_UNIX) as sock:
        sock.settimeout(3 if app else 0.4)
        sock.connect(str(path))
        sock.sendall(json.dumps(request, ensure_ascii=False).encode() + b"\n")
        with sock.makefile("rb") as stream:
            line = stream.readline(1048577)
        if len(line) > 1048576 or not line.endswith(b"\n"):
            raise ValueError("invalid frame")
        return json.loads(line)


def desktop(rows):
    focused = [w for w in rows if w.get("is_focused") is True]
    return (len(focused) == 1 and focused[0].get("is_plane_active", True)
            and focused[0].get("active_window_id", -1) is None)


def home(text=None):
    request = {"v": 1, "op": "state"}
    if text is not None:
        request.update(op="send", text=text)
    reply = rpc(os.environ["YOHAKU_DESKTOP_SOCKET"], request, app=True)
    if (reply.get("v") != 1 or reply.get("ok") is not True
            or not all(isinstance(reply.get(k), str) and reply[k]
                       for k in ("botId", "conversationId"))
            or not isinstance(reply.get("answer"), str)
            or not isinstance(reply.get("busy"), bool)):
        raise ValueError("invalid home response")
    return reply
