"""Fetch only the two pinned, free OpenTTD inputs used on disposable CI runners."""
from pathlib import Path
import hashlib
import shutil
import subprocess
import sys
import tempfile
import urllib.request
import zipfile

def install(root, url, digest):
    with tempfile.TemporaryFile() as data:
        with urllib.request.urlopen("https://cdn.openttd.org/" + url, timeout=35) as resp:
            shutil.copyfileobj(resp, data)
        data.seek(0)
        if hashlib.file_digest(data, "sha256").hexdigest() != digest:
            raise ValueError("OpenTTD input checksum mismatch")
        data.seek(0)
        with zipfile.ZipFile(data) as z:
            z.extractall(root)

def get_game(root):
    root.mkdir(parents=True, exist_ok=False)
    install(root, "openttd-releases/14.1/openttd-14.1-windows-win64.zip",
            "3db67e93afbf6cb46db0c1f0ec364fb28abb12ee867202b2c86775cf6a9eebf0")
    exe, = root.rglob("openttd.exe")
    install(exe.parent / "baseset", "opengfx-releases/7.1/opengfx-7.1-all.zip",
            "928fcf34efd0719a3560cbab6821d71ce686b6315e8825360fba87a7a94d7846")
    return exe

def game_command(exe):
    return [str(exe), "-c", str(exe.parent/"openttd.cfg"), "-x", "-v", "null:ticks=2",
            "-m", "null", "-s", "null", "-g", "-G", "26411"]

if __name__=="__main__":
    game = get_game(Path(sys.argv[1]).resolve())
    subprocess.run([*game_command(game), "-d", "misc=2"], cwd=game.parent, timeout=40, check=True)
    print("OpenTTD 14.1 initialization and two headless game ticks completed")
