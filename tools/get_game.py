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
        with urllib.request.urlopen("https://github.com/" + url, timeout=35) as resp:
            shutil.copyfileobj(resp, data)
        data.seek(0)
        if hashlib.file_digest(data, "sha256").hexdigest() != digest:
            raise ValueError("OpenTTD input checksum mismatch")
        data.seek(0)
        if url.endswith(".tar"):
            root.mkdir(exist_ok=True)
            with (root/"opengfx2.tar").open("xb") as target:
                shutil.copyfileobj(data, target)
            return
        with zipfile.ZipFile(data) as z:
            z.extractall(root)

def get_game(root):
    root.mkdir(parents=True, exist_ok=False)
    install(root, "JGRennison/OpenTTD-patches/releases/download/jgrpp-0.74.0/openttd-jgrpp-0.74.0-windows-win64.zip",
            "e18f54b2c4b16acc0d62197bdbfc1910cddebaef2b18be6f69a82e39486b5ae7")
    exe, = root.rglob("openttd.exe")
    install(exe.parent / "baseset", "OpenTTD/OpenGFX2/releases/download/0.9/OpenGFX2_Classic-20261202-main-ge51dbe9556.tar",
            "3d48ab3b2eff49beaff7ace93f42714d20cbb9c4d087745488ae23ffce6e6c2c")
    return exe

def game_command(exe):
    return [str(exe), "-c", str(exe.parent/"openttd.cfg"), "-x", "-v", "null:ticks=2",
            "-m", "null", "-s", "null", "-g", "-G", "26411"]

if __name__=="__main__":
    game = get_game(Path(sys.argv[1]).resolve())
    subprocess.run([*game_command(game), "-d", "misc=2"], cwd=game.parent, timeout=40, check=True)
    print("OpenTTD JGR 0.74.0 initialization and two headless game ticks completed")
