"""Filesystem snapshots shared by acceptance checks and manual measurements."""
import hashlib
import os


def snapshot(root):
    entries = {}
    for p in root.rglob('*'):
        mode = p.lstat().st_mode
        if p.is_symlink():
            value = os.readlink(p)
        elif p.is_file():
            value = hashlib.sha256(p.read_bytes()).digest()
        else:
            value = None
        entries[p.relative_to(root)] = (mode, value)
    return entries


def text_snapshot(root):
    return {str(p.relative_to(root)): (p.lstat().st_mode, os.readlink(p) if p.is_symlink()
            else hashlib.sha256(p.read_bytes()).hexdigest() if p.is_file() else None)
            for p in root.rglob('*')}
