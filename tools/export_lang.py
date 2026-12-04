"""Export the vendor EK375 Pro .lan language files to one JSON file per language.

Parsing: UTF-16LE text, INI-like [SECTION] headers,
key=value lines. Output: ui/assets/lang/<code>.json, a flat object mapping the
numeric string id to its text. The code is the .lan file's stem (LCID).

Run with:  python -I tools/export_lang.py
"""
import collections
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
SRC_DIR = os.path.join(REPO, "E-Dra EK375Pro Driver", "language")
OUT_DIR = os.path.join(REPO, "ui", "assets", "lang")

SECTION_RE = re.compile(r"^\[([^\]]+)\]$")
ID_RE = re.compile(r"^\d+$")


def load(path, errors):
    """Parse one .lan file. Returns OrderedDict section -> OrderedDict key -> value."""
    name = os.path.basename(path)
    data = open(path, "rb").read()
    text = data.decode("utf-16le", "replace").replace("﻿", "")
    sections = collections.OrderedDict()
    cur = None
    for lineno, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line:
            continue
        m = SECTION_RE.match(line)
        if m:
            cur = m.group(1).strip()
            sections.setdefault(cur, collections.OrderedDict())
            continue
        if "=" not in line:
            errors.append(f"{name}:{lineno}: line without '=' or section header: {line!r}")
            continue
        k, v = line.split("=", 1)
        k = k.strip()
        v = v.strip()
        if cur is None:
            errors.append(f"{name}:{lineno}: key outside any section: {k!r}")
            continue
        if not ID_RE.match(k):
            errors.append(f"{name}:{lineno}: non-numeric id {k!r} in [{cur}]")
        if k in sections[cur]:
            errors.append(f"{name}:{lineno}: duplicate id {k} in [{cur}]")
        sections[cur][k] = v
    return sections


def main():
    errors = []
    files = sorted(f for f in os.listdir(SRC_DIR) if f.lower().endswith(".lan"))
    if not files:
        print(f"no .lan files in {SRC_DIR}", file=sys.stderr)
        return 1

    os.makedirs(OUT_DIR, exist_ok=True)
    summary = []
    for f in files:
        code = os.path.splitext(f)[0]
        sections = load(os.path.join(SRC_DIR, f), errors)

        # Ids repeat across sections (e.g. 2, 3, 4 in both MAIN.DIALOG and
        # KB.DIALOG), so the output is nested: section -> id -> text.
        nested = collections.OrderedDict()
        total = 0
        for sec, vals in sections.items():
            ordered = sorted(vals.items(), key=lambda kv: int(kv[0]))
            nested[sec] = collections.OrderedDict(ordered)
            total += len(ordered)

        out_path = os.path.join(OUT_DIR, code + ".json")
        with open(out_path, "w", encoding="utf-8", newline="\n") as fh:
            json.dump(nested, fh, ensure_ascii=False, indent=2)
            fh.write("\n")
        per_sec = {sec: len(vals) for sec, vals in nested.items()}
        summary.append((code, f, total, per_sec))

    print("OUTPUT")
    for code, f, n, per_sec in summary:
        print(f"  {code}.json  source={f}  strings={n}  per_section={per_sec}")
    print("PARSE ERRORS")
    if errors:
        for e in errors:
            print("  " + e)
    else:
        print("  none")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
