"""Stage Tauri's exact upstream NSIS toolset for a fresh hosted Windows job."""
from dataclasses import dataclass
import hashlib
import os
from pathlib import Path, PurePosixPath
import shutil
import subprocess
import tempfile
import time
import zipfile


@dataclass(frozen=True)
class Asset:
    name: str
    urls: tuple[str, ...]
    size: int
    sha1: str
    sha256: str


# Same versions and SHA-1 pins as tauri-cli-v2.10.1; SHA-256 and sizes
# independently match the official GitHub release asset receipts.
ARCHIVE = Asset(
    "nsis-3.11.zip",
    (
        "https://github.com/tauri-apps/binary-releases/releases/download/nsis-3.11/nsis-3.11.zip",
        "https://api.github.com/repos/tauri-apps/binary-releases/releases/assets/317051073",
    ),
    2361546,
    "ef7ff767e5cbd9edd22add3a32c9b8f4500bb10d",
    "c7d27f780ddb6cffb4730138cd1591e841f4b7edb155856901cdf5f214394fa1",
)
PLUGIN = Asset(
    "nsis_tauri_utils.dll",
    (
        "https://github.com/tauri-apps/nsis-tauri-utils/releases/download/nsis_tauri_utils-v0.5.3/nsis_tauri_utils.dll",
        "https://api.github.com/repos/tauri-apps/nsis-tauri-utils/releases/assets/345882097",
    ),
    34304,
    "75197fee3c6a814fe035788d1c34ead39349b860",
    "5ba143b5db4a87d32d6e7802e033330aae56cbceabe0d1e3ba41948385ad4709",
)
ZIP_ROOT = "nsis-3.11"
PLUGIN_PATH = "Plugins/x86-unicode/additional/nsis_tauri_utils.dll"
REQUIRED = {
    PLUGIN_PATH, "makensis.exe", "Bin/makensis.exe", "Stubs/lzma-x86-unicode",
    "Stubs/lzma_solid-x86-unicode", "Include/MUI2.nsh", "Include/FileFunc.nsh",
    "Include/x64.nsh", "Include/nsDialogs.nsh", "Include/WinMessages.nsh",
    "Include/Win/COM.nsh", "Include/Win/Propkey.nsh", "Include/Win/RestartManager.nsh",
}


def verify(file: Path, asset: Asset) -> None:
    if file.stat().st_size != asset.size:
        raise ValueError(f"{asset.name}: size mismatch")
    data = file.read_bytes()
    if hashlib.sha256(data).hexdigest() != asset.sha256 or hashlib.sha1(data).hexdigest() != asset.sha1:
        raise ValueError(f"{asset.name}: checksum mismatch")


def download_verified(asset: Asset, output: Path) -> None:
    curl = "curl.exe" if os.name == "nt" else "curl"
    for i, url in enumerate(asset.urls + asset.urls):
        try:
            output.unlink(missing_ok=True)
            subprocess.run([
                curl, "--disable", "--fail", "--silent", "--show-error", "--location",
                "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "15",
                "--max-time", "45", "--max-filesize", str(asset.size),
                "--header", "Accept: application/octet-stream", "--output", str(output), url,
            ], check=True)
            verify(output, asset)
            return
        except (OSError, ValueError, subprocess.CalledProcessError) as error:
            print(f"{asset.name}: verified fetch attempt {i + 1} failed ({type(error).__name__})", flush=True)
            if i >= 1:
                time.sleep(2)
    raise RuntimeError(f"{asset.name}: no download matched the locked upstream bytes")


def install_verified(zip_path: Path, plugin_path: Path, cache: Path,
                     archive: Asset = ARCHIVE, plugin: Asset = PLUGIN) -> Path:
    verify(zip_path, archive)
    verify(plugin_path, plugin)
    target = cache / "NSIS"
    if os.path.lexists(target):
        raise FileExistsError("Expected a fresh Tauri NSIS tools directory")
    with tempfile.TemporaryDirectory(prefix="ccdesk-nsis-stage-", dir=cache) as scratch:
        stage = Path(scratch)
        seen = set()
        with zipfile.ZipFile(zip_path) as source:
            for entry in source.infolist():
                name = entry.filename
                path = PurePosixPath(name)
                parts = name.rstrip("/").split("/")
                if (not path.parts or path.parts[0] != ZIP_ROOT or name.startswith("/")
                        or any(part in ("", ".", "..") for part in parts)
                        or "\\" in name or ":" in name
                        or name.rstrip("/").casefold() in seen):
                    raise ValueError("Invalid NSIS archive path")
                seen.add(name.rstrip("/").casefold())
            source.extractall(stage)
        root = stage / ZIP_ROOT
        for member in REQUIRED - {PLUGIN_PATH}:
            if not (root / member).is_file():
                raise ValueError(f"Unexpected NSIS layout: missing {member}")
        plugin_output = root / PLUGIN_PATH
        plugin_output.parent.mkdir(parents=True, exist_ok=True)
        with plugin_path.open("rb") as verified, plugin_output.open("xb") as output:
            shutil.copyfileobj(verified, output)
        verify(plugin_output, plugin)
        root.rename(target)
    return target


def main() -> None:
    if os.name != "nt" or os.environ.get("GITHUB_ACTIONS") != "true":
        raise RuntimeError("NSIS bootstrap is restricted to hosted Windows workflow jobs")
    cache = Path(os.environ["LOCALAPPDATA"]) / "tauri"
    if not cache.is_absolute() or cache.parent.is_symlink() or cache.parent.is_junction():
        raise ValueError("Unexpected Windows LocalAppData")
    cache.mkdir(exist_ok=True)
    if cache.is_symlink() or cache.is_junction():
        raise ValueError("Unexpected Tauri tools directory")
    if os.path.lexists(cache / "NSIS"):
        raise FileExistsError("Expected a fresh Tauri NSIS tools directory")
    with tempfile.TemporaryDirectory(prefix="ccdesk-nsis-download-") as scratch:
        files = Path(scratch)
        archive, plugin = files / ARCHIVE.name, files / PLUGIN.name
        download_verified(ARCHIVE, archive)
        download_verified(PLUGIN, plugin)
        install_verified(archive, plugin, cache)
    print("Staged exact Tauri NSIS 3.11 and plugin 0.5.3 (both hashes verified)")


if __name__ == "__main__":
    main()
