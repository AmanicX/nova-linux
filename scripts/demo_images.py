"""Export VM scanout captures without overwriting earlier demos."""
from pathlib import Path
import subprocess


def export_screenshots(logs: Path, destination: Path, title: str) -> Path:
    folder = destination.expanduser() / f"{title}-{logs.name}"
    folder.mkdir(parents=True)
    for screenshot in sorted(logs.glob("*.ppm")):
        subprocess.run(
            ["ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error", "-n",
             "-i", str(screenshot), "-frames:v", "1", "-update", "1",
             str(folder / f"{screenshot.stem}.png")],
            check=True,
        )
    return folder
