"""Canonical repository-to-portable data mapping, shared by staging and updater inventory."""
import hashlib
from pathlib import Path

CUSTOM_ORIGINALS = {
    f"lua/custom/{name}": f"data/{name}"
    for name in ("USER_EquipmentProperties.lua", "USER_SkillTriggers.lua", "USER_AttackTriggers.lua")
}

def portable_assets(root: Path, profile: dict):
    """Yield (portable path, repository source path, profile hash if applicable)."""
    official = (root / "rust/data/official-inputs.txt").read_text(encoding="utf-8").splitlines()
    files = [name.strip() for name in official if name.strip()]
    if len(files) != len(set(files)) or any(Path(name).name != name or name in {".", ".."} for name in files):
        raise ValueError("invalid official file inventory")
    for name in files:
        yield f"data/{name}", root / "data" / name, None
    for file in sorted((root / "data/monster").glob("*.json")):
        if not file.stem.isascii() or not file.stem.isdecimal() or str(int(file.stem)) != file.stem or not 0 < int(file.stem) < 2**32:
            raise ValueError(f"invalid monster snapshot: {file.name}")
        yield f"data/monster/{file.name}", file, None
    for asset in profile["catalogs"].values():
        path = f"json/{asset['path']}"
        yield f"data/ruleset/{path}", root / "rust/data" / path, asset["sha256"]
    for asset in profile["custom_lua"]:
        path = asset["path"]
        yield f"data/ruleset/{path}", root / CUSTOM_ORIGINALS.get(path, f"rust/data/{path}"), asset["sha256"]

def checked_asset(path: Path, expected: str | None, limit: int):
    if path.is_symlink() or not path.is_file() or path.stat().st_size <= 0 or path.stat().st_size > limit:
        raise ValueError(f"invalid managed asset: {path}")
    with path.open("rb") as file:
        digest = hashlib.file_digest(file, "sha256").hexdigest()
    if expected is not None and digest != expected:
        raise ValueError(f"ruleset asset hash mismatch: {path}")
    return path.stat().st_size, digest

def branch_inventory(root: Path, manifest: dict):
    """Do not duplicate existing profile hashes; record current source hashes, not frozen provenance."""
    profile = next(p for p in manifest["profiles"] if p["id"] == manifest["default_ruleset_id"])
    rows = []
    for dest, source, expected in portable_assets(root, profile):
        size, digest = checked_asset(source, expected, 1024**2 if dest.startswith("data/monster/") else 64*1024**2)
        row = {"path": dest, "size": size}
        if expected is None:
            row["sha256"] = digest
        rows.append(row)
    return sorted(rows, key=lambda x: x["path"])
