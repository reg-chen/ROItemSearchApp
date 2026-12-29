#!/usr/bin/env python3
"""Generate portable Windows dependency notices from the locked dependency graph.

No licensing judgement is inferred from SPDX declarations. Copy the exact
notices shipped by each registry crate, plus pinned supplemental source notices
for packages which omit them. Reuse identical text by SHA256. Include build
dependencies conservatively, exclude dev-only crates. No network retrieval of
notice content at packaging time.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[3]
LICENSES = ROOT / "rust/desktop/licenses"
TARGET = "x86_64-pc-windows-msvc"

def digest(data):
    return hashlib.sha256(data).hexdigest()

def production_packages(metadata):
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    todo = [metadata["resolve"]["root"]]
    seen = set()
    while todo:
        identity = todo.pop()
        if identity in seen:
            continue
        seen.add(identity)
        for dependency in nodes[identity]["deps"]:
            if any(k["kind"] in (None, "build") for k in dependency["dep_kinds"]):
                todo.append(dependency["pkg"])
    return sorted((packages[i] for i in seen if packages[i]["source"]), key=lambda p:(p["name"],p["version"],p["id"]))

def is_notice(path):
    return path.is_file() and path.name.upper().startswith(("LICENSE","LICENCE","COPYING","COPYRIGHT","NOTICE","UNLICENSE"))

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--metadata", type=Path, help="Reuse previously retrieved target-filtered Cargo metadata")
    args = parser.parse_args()
    metadata = json.loads(args.metadata.read_text(encoding="utf-8")) if args.metadata else json.loads(subprocess.check_output([
        "cargo","metadata","--locked","--format-version","1","--filter-platform",TARGET,
        "--manifest-path",str(ROOT/"rust/desktop/src-tauri/Cargo.toml")
    ]))
    supplemental=json.loads((LICENSES/"supplemental.json").read_text(encoding="utf-8"))
    assert supplemental["schema_version"]==1
    entries=production_packages(metadata)
    texts={}
    index=[
        "ROItemSearchApp — third-party dependency notices",
        f"Target: {TARGET}; derived from locked Cargo metadata (normal and build dependencies, excluding dev-only).",
        "Package license expressions are declarations, not a legal interpretation. All included notices are reproduced from source.",
        "Project code: GNU GPL v3.0, see packaged LICENSE. Game assets and data remain with their respective owners; see SOURCE-README.md.",
        "Microsoft Edge WebView2 Runtime is a separate system component. The bundled static loader and SDK notices are listed below.",
        "",
    ]
    def notice(data, filename, source):
        if len(data)>1024*1024:
            raise ValueError(f"notice exceeds limit: {filename}")
        sha=digest(data)
        if sha not in texts:
            texts[sha]={"data":data.decode("utf-8-sig",errors="strict"),"sources":[]}
        record=f"{filename} — {source}"
        if record not in texts[sha]["sources"]:
            texts[sha]["sources"].append(record)
        return sha
    for p in entries:
        key=f"{p['name']}@{p['version']}"
        crate=Path(p["manifest_path"]).parent
        refs=[]
        paths={f for f in crate.iterdir() if is_notice(f)}
        if p.get("license_file"):
            explicit=crate/p["license_file"]
            if not explicit.is_file():raise ValueError(f"missing declared license_file for {key}")
            paths.add(explicit)
        for f in sorted(paths):
            refs.append(notice(f.read_bytes(),str(f.relative_to(crate)),f"Cargo package {key}"))
        for filename in supplemental["packages"].get(key,[]):
            source=supplemental["files"][filename]
            data=(LICENSES/"supplemental"/filename).read_bytes()
            if digest(data)!=source["sha256"]:
                raise ValueError(f"pinned supplemental notice changed: {filename}")
            refs.append(notice(data,filename,source["source"]))
        if key==supplemental["webview2_sdk"]["package"]:
            loader=crate/"x64/WebView2LoaderStatic.lib"
            if digest(loader.read_bytes())!=supplemental["webview2_sdk"]["x64_static_loader_sha256"]:
                raise ValueError("WebView2 SDK loader changed; update verified SDK notices")
        if not refs:
            raise ValueError(f"No license/notice text for {key}; add a verified source notice before distribution")
        index.extend([key,f"  Declared license: {p.get('license') or 'see declared license_file'}",
                      f"  Source: {p.get('repository') or p['source']}",
                      "  Notice SHA256: "+", ".join(dict.fromkeys(refs))])
    index.extend(["","Full notice texts (SHA256 identifies original exact bytes; shared texts reproduced once)",""])
    for sha,record in sorted(texts.items()):
        index.extend(["="*72,sha,*record["sources"],"-"*72,record["data"],""])
    args.output.write_text("\n".join(index),encoding="utf-8",newline="\n")
    print(f"{len(entries)} locked third-party packages; {len(texts)} unique notice texts")

if __name__=="__main__":
    try:main()
    except (OSError,ValueError,subprocess.CalledProcessError) as error:sys.exit(f"third-party notices: {error}")
