"""Build the Linux x86-64 AppImage from the locked engine and an explicit file list."""
import hashlib
import json
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
RUNTIME = "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64"
LICENSE = "https://raw.githubusercontent.com/AppImage/type2-runtime/20251108/LICENSE"


def download(url, expected):
    with urllib.request.urlopen(url, timeout=60) as response:
        data = response.read(4 * 1024 * 1024)
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError(f"Unexpected SHA-256 for {url}")
    return data


def notices(folder, packages):
    folder.mkdir(parents=True)
    for name in ("LICENSE-MIT", "LEGAL.md", "docs/INSTALL.md"):
        shutil.copyfile(ROOT / name, folder / Path(name).name)
    (folder / "AppImage-runtime-LICENSE").write_bytes(download(
        LICENSE, "aa154fc9070614bbe7921f89db11efd1dba7a1f3a41685958110e2230f9c0ca1"))
    with (folder / "THIRD_PARTY_NOTICES.txt").open("w", encoding="utf-8") as out:
        for pkg in sorted(packages, key=lambda p: (p["name"], p["version"])):
            if not pkg["source"]:
                continue
            print(pkg["name"], pkg["version"], pkg["license"], pkg["repository"], file=out)
            directory = Path(pkg["manifest_path"]).parent
            for path in sorted(directory.iterdir()):
                if path.is_file() and path.name.upper().startswith(("LICENSE", "COPYING", "NOTICE")):
                    print(path.name, path.read_text(encoding="utf-8"), sep="\n", file=out)


def main():
    if (platform.system(), platform.machine()) != ("Linux", "x86_64"):
        raise SystemExit("Build on x86-64 Linux.")
    subprocess.run(["cargo", "build", "--release", "--locked"], cwd=ROOT, check=True)
    meta = json.loads(subprocess.check_output([
        "cargo", "metadata", "--format-version=1", "--locked",
        "--filter-platform", "x86_64-unknown-linux-gnu"], cwd=ROOT))
    binary = Path(meta["target_directory"]) / "release/looking-glass"
    runtime = download(RUNTIME, "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d")
    output = ROOT / "dist/LookingGlass-x86_64.AppImage"
    output.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        app = Path(tmp) / "AppDir"
        (app / "usr/bin").mkdir(parents=True)
        for source, target in [(binary, "usr/bin/looking-glass"), (ROOT / "launch.sh", "AppRun")]:
            shutil.copyfile(source, app / target)
            (app / target).chmod(0o755)
        notices(app / "usr/share/doc/looking-glass", meta["packages"])
        (app / "looking-glass.desktop").write_text("""[Desktop Entry]
Name=Looking Glass
Type=Application
Exec=looking-glass
Icon=looking-glass
Categories=Game;
Terminal=false
""")
        (app / "looking-glass.svg").write_text("""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128">
<rect width="128" height="128" rx="24" fill="#141824"/>
<ellipse cx="64" cy="61" rx="39" ry="50" fill="#76afc7" stroke="#e9ca88" stroke-width="7"/>
<path d="M40 61L68 26M45 79L79 35" stroke="#f5f7fb" stroke-width="6"/>
</svg>""")
        (app / ".DirIcon").symlink_to("looking-glass.svg")
        squash = Path(tmp) / "payload"
        subprocess.run(["mksquashfs", app, squash, "-noappend", "-all-root",
                        "-no-xattrs", "-no-progress", "-comp", "gzip"], check=True)
        with tempfile.NamedTemporaryFile(dir=output.parent, delete=False) as out:
            out.write(runtime)
            with squash.open("rb") as payload:
                shutil.copyfileobj(payload, out)
        candidate = Path(out.name)
        candidate.chmod(0o755)
        candidate.replace(output)
    digest = hashlib.sha256(output.read_bytes()).hexdigest()
    output.with_suffix(".AppImage.sha256").write_text(f"{digest}  {output.name}\n")
    print(output, digest)


if __name__ == "__main__":
    main()
