#!/usr/bin/env python3
"""Writes packaging/THIRD-PARTY-LICENSES: the licenses of the libraries and
icons built into the programs, which ask to come along with every copy.

Run it after Cargo.lock changes (`make licenses`); `--check` only tells
whether the file is current. The texts are the files the crates ship, read
from cargo's own folders.
"""

import json
import pathlib
import re
import subprocess
import sys
from collections import defaultdict

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "packaging/THIRD-PARTY-LICENSES"

# Every system Prism Type is built for, since each has libraries of its own.
TARGETS = [
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-unknown-freebsd",
    "x86_64-unknown-openbsd",
]

# Crates that ship no license file, with the copyright line of the MIT
# license in their repository.
LACKING = {
    "profiling": "Copyright (c) 2020 Philip Degarmo and other contributors",
    "svg_fmt": "Copyright (c) 2019 Nicolas Silva",
    "zune-core": "Copyright (c) zune-image developers",
    "zune-jpeg": "Copyright (c) zune-image developers",
}
# Licenses that ask for no notice.
FREE = {"CC0-1.0"}
# Crates that build a font into the program without printing its license.
FONTS = {
    "sctk-adwaita": (
        "Font: Cantarell, for the title of a window that draws its own frame",
        "Copyright (c) 2009-2011, Understanding Limited (dave@understandinglimited.com),\n"
        "Copyright (c) 2010-2011, Jakub Steiner (jimmac@gmail.com).",
    ),
}
OFL = ROOT / "packaging/OFL-1.1.txt"

NAMES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "OFL")
# Folders whose files are not built into a program.
UNBUILT = {"tests", "examples", "scripts", "benches"}

MIT = re.compile(
    r"Permission is hereby granted, free of charge, to any person obtaining a copy of "
    r"(this|the) software".replace(" ", r"\s+"),
    re.IGNORECASE,
)
# Of licenses to choose from, the first of these is taken.
CHOICES = [("MIT", MIT), ("Apache-2.0", re.compile("Apache License"))]

INTRO = """\
Third-party licenses
====================

The programs of Prism Type contain the icons and libraries below. Where one
may be used under several licenses, the one printed here was chosen. The
licenses of the word lists are in DATA-LICENSE.

Written by scripts/gen-licenses.py; don't edit it by hand.
"""


def crates():
    """Every crate the programs are built from, by name and version."""
    found = {}
    for target in TARGETS:
        command = ["cargo", "metadata", "--locked", "--format-version", "1"]
        out = subprocess.run(
            [*command, "--filter-platform", target],
            cwd=ROOT, stdout=subprocess.PIPE, check=True,
        ).stdout
        meta = json.loads(out)
        packages = {p["id"]: p for p in meta["packages"]}
        nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
        todo, seen = list(meta["workspace_members"]), set()
        while todo:
            id = todo.pop()
            if id in seen:
                continue
            seen.add(id)
            if packages[id]["source"]:
                found[packages[id]["name"], packages[id]["version"]] = packages[id]
            todo += [
                dep["pkg"]
                for dep in nodes[id]["deps"]
                if any(kind["kind"] is None for kind in dep["dep_kinds"])
            ]
    return [found[key] for key in sorted(found)]


def license_files(crate):
    """The license texts of a crate, by their path in it."""
    folder = pathlib.Path(crate["manifest_path"]).parent
    files = {}
    for file in sorted(folder.rglob("*")):
        path = file.relative_to(folder)
        if UNBUILT.isdisjoint(path.parts) and file.name.upper().startswith(NAMES):
            if file.is_file():
                files[path] = file.read_text(encoding="utf-8").strip("\n")
    return files


def chosen(crate, files):
    """The files to print: all, or those of one license out of several."""
    options = crate["license"] or ""
    if " AND " in options or not re.search(r" OR |/", options):
        return files
    top = {path: text for path, text in files.items() if len(path.parts) == 1}
    for name, mark in CHOICES:
        picked = {path: text for path, text in top.items() if mark.search(text)}
        if name in options and picked:
            notices = {p: t for p, t in top.items() if p.name.upper().startswith("NOTICE")}
            return picked | notices | {p: t for p, t in files.items() if p not in top}
    return files


def same(text):
    """A text without what doesn't make it another license."""
    return " ".join(text.replace("“", '"').replace("”", '"').split()).lower()


def main():
    found = crates()
    files = {(c["name"], c["version"]): license_files(c) for c in found}
    by_repository = {
        c["repository"]: files[c["name"], c["version"]]
        for c in found
        if c["repository"] and files[c["name"], c["version"]]
    }

    # MIT differs only in its copyright lines: they are listed, and the text
    # is printed once. Any other text is printed once for all it covers.
    mit = defaultdict(lambda: defaultdict(list))
    others = defaultdict(list)
    texts = {}
    lacking = []
    for crate in found:
        name = f"{crate['name']} {crate['version']}"
        own = files[crate["name"], crate["version"]] or by_repository.get(crate["repository"], {})
        if not own and crate["name"] in LACKING:
            mit[None][LACKING[crate["name"]]].append(name)
        elif not own and crate["license"] not in FREE:
            lacking.append(f"{name} ({crate['license']}, {crate['repository']})")
        for path, text in chosen(crate, own).items():
            part = name if len(path.parts) == 1 else f"{name}, {path.parent}"
            start = MIT.search(text)
            # Much before it means a file of several licenses.
            if start and start.start() < 600:
                lines = [line.strip() for line in text[: start.start()].splitlines()]
                body = text[start.start() :]
                titles = r"(the )?(mit|expat) license( \(mit\))?[.:]?|[=#*-]*"
                head = "\n".join(l for l in lines if not re.fullmatch(titles, l.lower()))
                key = same(body)
                texts.setdefault(key, body)
                mit[key][head].append(part)
            else:
                key = same(text)
                texts.setdefault(key, text)
                others[key].append(part)
    if lacking:
        sys.exit(
            "These crates ship no license file. Look in their repositories, and add "
            "them to LACKING in scripts/gen-licenses.py:\n  " + "\n  ".join(lacking)
        )
    usual = max((key for key in mit if key), key=lambda key: len(mit[key]))
    for head, names in mit.pop(None, {}).items():
        mit[usual][head] += names

    icons = next(c for c in found if c["name"] == "nokmagi")
    icons = pathlib.Path(icons["manifest_path"]).parent / "assets/icons/LICENSE"
    out = [INTRO]

    def section(title, *parts):
        out.append(f"{'-' * 78}\n{title}\n{'-' * 78}\n")
        out.extend(f"{part}\n" for part in parts)

    section(
        "Icons: Fluent UI System Icons, with heavier lines\n"
        "https://github.com/microsoft/fluentui-system-icons",
        icons.read_text(encoding="utf-8").strip("\n"),
    )
    for crate in found:
        if crate["name"] in FONTS:
            title, holders = FONTS[crate["name"]]
            section(title, holders, OFL.read_text(encoding="utf-8").strip("\n"))
    for key, heads in sorted(mit.items(), key=lambda item: (-len(item[1]), item[0])):
        holders = [
            ", ".join(names) + "".join(f"\n    {line}" for line in head.splitlines())
            for head, names in sorted(heads.items(), key=lambda item: item[1])
            if "nokmagi" not in names[0] or "assets/icons" not in names[0]
        ]
        if holders:
            section("MIT License", "\n".join(holders), texts[key])
    for key, names in sorted(others.items(), key=lambda item: item[1]):
        section(", ".join(names), texts[key])
    text = "\n".join(out)

    if "--check" in sys.argv[1:]:
        if not OUT.exists() or OUT.read_text(encoding="utf-8") != text:
            sys.exit(f"{OUT.relative_to(ROOT)} is not current: run `make licenses`.")
        return
    OUT.write_text(text, encoding="utf-8")
    print(f"{OUT.relative_to(ROOT)}: {len(found)} crates, {len(text) // 1024} KB")


main()
