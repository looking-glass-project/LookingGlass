"""Exercise the actual Linux image in an isolated profile without retail data or X."""
import os
from pathlib import Path
import subprocess
import tempfile
import zipfile

IMAGE = Path(__file__).resolve().parents[1] / "dist/LookingGlass-x86_64.AppImage"


def check(root):
    profile = root / "test profile"
    env = dict(os.environ, XDG_DATA_HOME=str(profile), APPIMAGE_EXTRACT_AND_RUN="1", DISPLAY="")
    config = profile / "looking-glass/private/data-path.txt"

    def run(*args, success=True):
        result = subprocess.run([IMAGE, *args], cwd=root, env=env, text=True,
                                stdin=subprocess.DEVNULL, capture_output=True, timeout=60)
        if (result.returncode == 0) != success:
            raise AssertionError((args, result.returncode, result.stdout, result.stderr))
        return result.stdout.splitlines()

    for name in ("first game", "second"):
        folder = root / name
        folder.mkdir()
        with zipfile.ZipFile(folder / "pak0.PK3", "w") as pack:
            pack.writestr("maps/skool1.bsp", b"")
            pack.writestr(f"maps/{name}.bsp", b"")
    run("--setup", "first game", "--list")
    assert config.read_text().strip() == str(root / "first game")
    assert run("--list") == ["first game", "skool1"]
    assert run("--data", "second", "--list") == ["second", "skool1"]
    (root / "invalid").mkdir()
    run("--setup", "invalid", "--list", success=False)
    assert run("--list") == ["first game", "skool1"]
    assert not (root / "private").exists()
    run("--setup", "second", "--list")
    assert run("--list") == ["second", "skool1"]
    print("PASS AppImage setup, persistence, temporary override, failed and successful reconfiguration")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        check(Path(tmp))
