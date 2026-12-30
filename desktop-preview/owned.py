"""Only remove this panel's socket after closing the last bound descriptor."""
import os
import stat
from pathlib import Path


class Owned:
    def __init__(self, root, server):
        self.root = root
        self.server = server
        self.directory = os.open(root, os.O_DIRECTORY | os.O_NOFOLLOW)
        try:
            meta = os.fstat(self.directory)
            if meta.st_uid != os.getuid() or stat.S_IMODE(meta.st_mode) != 0o700:
                raise PermissionError("private directory required")
            server.bind(str(root / "show.sock"))
            self.fd = os.open("show.sock", os.O_PATH | os.O_NOFOLLOW, dir_fd=self.directory)
        except OSError:
            os.close(self.directory)
            raise

    def close(self):
        self.server.close()
        try:
            if not os.path.samestat(os.fstat(self.directory), self.root.lstat()):
                return False
            for row in Path("/proc/net/unix").read_text().splitlines()[1:]:
                fields = row.split(maxsplit=7)
                if len(fields) == 8 and fields[7] == str(self.root / "show.sock"):
                    return False
            meta = os.stat("show.sock", dir_fd=self.directory, follow_symlinks=False)
            if (not os.path.samestat(meta, os.fstat(self.fd)) or meta.st_uid != os.getuid()
                    or meta.st_nlink != 1 or not stat.S_ISSOCK(meta.st_mode)):
                return False
            os.unlink("show.sock", dir_fd=self.directory)
            return True
        except FileNotFoundError:
            return False
        finally:
            os.close(self.fd)
            os.close(self.directory)
