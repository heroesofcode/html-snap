"""Makes the Python wheels from the files of a release:

    python packages/pip/build.py <folder with the html-snap-*.tar.gz and .zip files>

They go to packages/pip/dist, one per system, with the version in Cargo.toml. A wheel is
a zip file: https://packaging.python.org/specifications/binary-distribution-format/
"""

import base64
import hashlib
import re
import shutil
import sys
import tarfile
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
DIST = HERE / "dist"

# The Linux executables are static: they run with glibc and with musl (Alpine).
SYSTEMS = {
    "aarch64-apple-darwin": ["macosx_11_0_arm64"],
    "x86_64-apple-darwin": ["macosx_10_12_x86_64"],
    "aarch64-unknown-linux-musl": [
        "manylinux2014_aarch64",
        "manylinux_2_17_aarch64",
        "musllinux_1_1_aarch64",
    ],
    "x86_64-unknown-linux-musl": [
        "manylinux2014_x86_64",
        "manylinux_2_17_x86_64",
        "musllinux_1_1_x86_64",
    ],
    # Windows on ARM runs x64 programs.
    "x86_64-pc-windows-msvc": ["win_amd64", "win_arm64"],
}

METADATA = """\
Metadata-Version: 2.4
Name: html-snap
Version: {version}
Summary: Snapshot tests for web pages, as rendered by the browser, on desktop and mobile
Keywords: snapshot,testing,html,screenshot,django
License-Expression: MIT
License-File: LICENSE
Classifier: Environment :: Console
Classifier: Framework :: Django
Classifier: Programming Language :: Rust
Classifier: Topic :: Software Development :: Testing
Project-URL: Documentation, https://heroesofcode.github.io/html-snap/
Project-URL: Source, https://github.com/heroesofcode/html-snap
Project-URL: Changelog, https://github.com/heroesofcode/html-snap/blob/main/CHANGELOG.md
Requires-Python: >=3.8
Description-Content-Type: text/markdown

{readme}"""


def executable(files: Path, target: str) -> tuple[str, bytes]:
    if "windows" in target:
        with zipfile.ZipFile(files / f"html-snap-{target}.zip") as archive:
            return "html-snap.exe", archive.read("html-snap.exe")

    with tarfile.open(files / f"html-snap-{target}.tar.gz") as archive:
        return "html-snap", archive.extractfile("html-snap").read()


def build(files: Path, version: str, target: str, platforms: list[str]) -> None:
    name, program = executable(files, target)
    info = f"html_snap-{version}.dist-info"
    tags = "".join(f"Tag: py3-none-{platform}\n" for platform in platforms)
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    contents = {
        f"html_snap-{version}.data/scripts/{name}": program,
        f"{info}/licenses/LICENSE": (ROOT / "LICENSE").read_bytes(),
        f"{info}/METADATA": METADATA.format(version=version, readme=readme).encode(),
        f"{info}/WHEEL": (
            "Wheel-Version: 1.0\nGenerator: html-snap\n"
            f"Root-Is-Purelib: false\n{tags}"
        ).encode(),
    }

    record = ""
    for path, data in contents.items():
        digest = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).decode()
        record += f"{path},sha256={digest.rstrip('=')},{len(data)}\n"
    contents[f"{info}/RECORD"] = f"{record}{info}/RECORD,,\n".encode()

    wheel = DIST / f"html_snap-{version}-py3-none-{'.'.join(platforms)}.whl"
    with zipfile.ZipFile(wheel, "w", zipfile.ZIP_DEFLATED) as archive:
        for path, data in contents.items():
            # A fixed date, so the same files make the same wheel.
            entry = zipfile.ZipInfo(path, (1980, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            mode = 0o755 if "/scripts/" in path else 0o644
            entry.external_attr = (0o100000 | mode) << 16
            archive.writestr(entry, data)

    print(wheel.relative_to(ROOT))


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit("usage: python packages/pip/build.py <folder with the files of a release>")

    cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    version = re.search(r'^version = "(.+)"$', cargo, re.MULTILINE).group(1)
    shutil.rmtree(DIST, ignore_errors=True)
    DIST.mkdir()

    for target, platforms in SYSTEMS.items():
        build(Path(sys.argv[1]), version, target, platforms)


if __name__ == "__main__":
    main()
