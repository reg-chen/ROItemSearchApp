#!/usr/bin/env python3
"""Verify original module payloads after mechanical module move and cargo fmt."""
import hashlib
import json
from pathlib import Path
import sys

root=Path(sys.argv[1]).resolve()
records=json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))
for row in records:
    p=root/"rust/src"/row["new"]
    text=p.read_text(encoding="utf-8")
    if row["old"].startswith("lib.rs:"):
        # rustfmt removes one trailing separator newline from split sections.
        text=text.split("\n",1)[1]+"\n"
    else:
        for old,new,original in row["includes"]:
            assert (p.parent/new).resolve() == (root/original).resolve(),row["old"]
            text=text.replace('"'+new+'"','"'+old+'"')
    actual=hashlib.sha256(text.encode()).hexdigest()
    if actual!=row["sha256_before"]:
        raise SystemExit(f"payload changed unexpectedly: {row['old']}")
print(f"Payload identity verified: {len(records)} moved/split modules")
