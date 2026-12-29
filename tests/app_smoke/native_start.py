"""Starts the app with its native screen and waits for the first frame (ADR 0024).

The app keeps `native-starting` beside its settings from just before the native
screen starts until a frame has been presented. This watches the file appear and
go while the program keeps running, with a home folder of its own.

    python tests/app_smoke/native_start.py --exe target/debug/impulcifer-app
"""

import argparse
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

FIRST_FRAME_SECONDS = 90


def picture(target: Path) -> None:
    """The whole display, where the system lets a program take it."""
    commands = {
        "darwin": ["screencapture", "-x", str(target)],
        "linux": ["import", "-window", "root", str(target)],
        "win32": ["powershell", "-NoProfile", "-Command", (
            "Add-Type -AssemblyName System.Windows.Forms,System.Drawing;"
            "$b=[Windows.Forms.SystemInformation]::VirtualScreen;"
            "$i=New-Object Drawing.Bitmap $b.Width,$b.Height;"
            "[Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location,[Drawing.Point]::Empty,$b.Size);"
            f"$i.Save('{target}')")],
    }
    try:
        subprocess.run(commands[sys.platform], check=True, timeout=30)
    except (OSError, subprocess.SubprocessError) as error:
        print(f"no picture of the screen: {error}")


def start(exe: Path, language: str, skin: str, theme: str, shot: Path | None) -> None:
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as home:
        settings = Path(home, ".impulcifer")
        settings.mkdir()
        (settings / "settings.json").write_text(json.dumps({
            "language": language, "language_selected": True, "skin": skin, "theme": theme,
        }), encoding="utf-8")
        marker = settings / "native-starting"
        env = dict(os.environ, HOME=home, USERPROFILE=home, LOCALAPPDATA=home, APPDATA=home)
        began = time.monotonic()
        app = subprocess.Popen([exe, "--frontend=native"], env=env, cwd=home)
        try:
            seen = False
            while not seen or marker.exists():
                seen = seen or marker.exists()
                code = app.poll()
                if code is not None:
                    raise SystemExit(f"the app ended with {code} before its first frame")
                if time.monotonic() - began > FIRST_FRAME_SECONDS:
                    raise SystemExit("no first frame" if seen else "the native screen was not started")
                time.sleep(0.005)
            print(f"{language} {skin} {theme}: first frame after {time.monotonic() - began:.1f} s")
            time.sleep(3)
            if shot:
                shot.mkdir(parents=True, exist_ok=True)
                picture(shot.resolve() / f"native-{sys.platform}-{language}-{skin}-{theme}.png")
            if app.poll() is not None:
                raise SystemExit(f"the app ended with {app.returncode} after its first frame")
        finally:
            app.kill()
            app.wait()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--exe", type=Path, required=True)
    parser.add_argument("--shots", type=Path, help="folder for a picture of each start")
    args = parser.parse_args()
    exe = args.exe if args.exe.exists() else args.exe.with_suffix(".exe")
    for language, skin, theme in [("en", "stable", "dark"), ("ko", "studio", "light"), ("ja", "stable", "light")]:
        start(exe.resolve(), language, skin, theme, args.shots)


if __name__ == "__main__":
    main()
