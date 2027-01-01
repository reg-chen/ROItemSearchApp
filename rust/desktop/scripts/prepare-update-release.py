#!/usr/bin/env python3
"""Generate the updater extension of the existing portable ruleset manifest.

Run after packaging the executable and portable data, only for an authorized
release repository. Does not publish, download or modify the source checkout.
"""
import argparse
import hashlib
import json
import re
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("portable", type=Path)
parser.add_argument("manifest_asset", type=Path)
parser.add_argument("--repo", required=True)
parser.add_argument("--tag", required=True)
parser.add_argument("--source", action="append", required=True, help="portable=https://.../{tag}/ or repository=https://.../{tag}/, in priority order")
args = parser.parse_args()
if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", args.repo) or not re.fullmatch(r"[A-Za-z0-9_.-]+", args.tag):
    parser.error("invalid release identity")
sources = []
for source in args.source:
    layout, separator, base = source.partition("=")
    if not separator or layout not in {"portable", "repository"} or not base.startswith("https://") or not base.endswith("/"):
        parser.error("invalid ordered source")
    sources.append({"layout": layout, "base": base})
root = args.portable.resolve(strict=True)
manifest_path = "data/ruleset/json/rulesets.json"
manifest = root / manifest_path
registry = json.loads(manifest.read_text(encoding="utf-8"))
if "updater" in registry and not registry["updater"].get("branch"):
    parser.error("use freshly staged portable data")
profile = next(p for p in registry["profiles"] if p["id"] == registry["default_ruleset_id"])
known = {"data/ruleset/json/" + a["path"]: a["sha256"] for a in profile["catalogs"].values()}
known.update(("data/ruleset/" + a["path"], a["sha256"]) for a in profile["custom_lua"])
# Frozen client-source evidence is not a current distribution hash.
checks_path = root / "DATA-SHA256.txt"
checks = {}
for row in checks_path.read_text(encoding="utf-8").splitlines():
    sha, path = row.split("  ", 1)
    if path in checks or not re.fullmatch(r"data/(?:[A-Za-z0-9_.-]+/)*[A-Za-z0-9_.-]+", path) or any(p in {".", ".."} for p in path.split("/")):
        parser.error("invalid staged data inventory")
    checks[path] = sha
files = []
managed_program = ["ROItemSearchApp.exe", "WebView2Loader.dll", "LICENSE", "SOURCE-README.md", "THIRD_PARTY_LICENSES.txt"]
for path in sorted(set(checks) | {p for p in managed_program if (root / p).is_file()}):
    file = root / path
    if file.resolve(strict=True) != file or not file.is_file() or file.stat().st_size <= 0 or file.stat().st_size > 128 * 1024**2:
        parser.error(f"invalid asset: {path}")
    with file.open("rb") as handle:
        sha = hashlib.file_digest(handle, "sha256").hexdigest()
    if path in checks and checks[path] != sha:
        parser.error(f"staged SHA mismatch: {path}")
    if path == manifest_path:
        continue
    row = {"path": path, "size": file.stat().st_size}
    if path in known:
        if known[path] != sha:
            parser.error(f"ruleset SHA mismatch: {path}")
    else:
        row["sha256"] = sha
    files.append(row)
if not any(a["path"] == "ROItemSearchApp.exe" for a in files):
    parser.error("missing application executable")
registry["updater"] = {"repository":args.repo,"release":args.tag,"platform":"windows-x64","sources":sources,"files":files}
data = (json.dumps(registry,ensure_ascii=False,indent=2)+"\n").encode("utf-8")
if len(data) > 4*1024**2 or sum(a["size"] for a in files)+len(data)>512*1024**2:
    parser.error("update package exceeds size limit")
if args.manifest_asset.exists():
    parser.error("manifest output already exists")
# Update checks only after all original files are verified. The standalone
# asset must be byte-identical to the manifest in the portable package.
with args.manifest_asset.open("xb") as output:
    output.write(data)
manifest.write_bytes(data)
checks[manifest_path] = hashlib.sha256(data).hexdigest()
checks_path.write_text("".join(f"{sha}  {path}\n" for path,sha in checks.items()),encoding="utf-8",newline="\n")
print(f"{len(files)} managed assets; updater source configured for {args.repo}/{args.tag}")
