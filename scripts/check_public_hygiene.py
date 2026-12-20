#!/usr/bin/env python3
"""Fail when tracked text or a release binary contains private material.

This is intentionally dependency-free so contributors and CI can run it with
the Python 3 installation provided by the macOS runner. It checks patterns that
commonly leak identity or credentials; it is a guardrail, not a replacement for
reviewing a diff before publishing.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path


PATTERNS = {
    "macOS home path": re.compile(r"/Users/[^/\s\"'<>]+/"),
    "Linux home path": re.compile(r"/home/(?!builder/)[^/\s\"'<>]+/"),
    "GitHub token": re.compile(r"(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})"),
    "AWS access key": re.compile(r"AKIA[0-9A-Z]{16}"),
    "private key": re.compile(r"BEGIN (?:RSA |EC |OPENSSH |DSA )?PRIVATE KEY"),
    "OpenAI-style key": re.compile(r"sk-[A-Za-z0-9_-]{20,}"),
    "email address": re.compile(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}"),
}

IMAGE_SUFFIXES = (".png", ".jpg", ".jpeg", ".svg", ".icns", ".ico", ".webp")
TEXT_SUFFIXES = {
    ".rs", ".toml", ".sql", ".json", ".yml", ".yaml", ".md", ".ts", ".tsx", ".js", ".css",
    ".html", ".sh", ".py", ".txt", ".xml", ".plist", ".lock", ".gitignore", ".example",
}


def is_allowed(candidate: str, pattern_name: str) -> bool:
    if pattern_name == "macOS home path" and candidate.startswith("/Users/[^/"):
        return True
    if pattern_name == "Linux home path" and candidate.startswith("/home/(?!builder"):
        return True
    if pattern_name == "email address":
        return candidate.lower().endswith(IMAGE_SUFFIXES)
    # The integration suite deliberately uses a non-functional fake key to prove
    # it is never written to SQLite. This branch also keeps this scanner quiet.
    if pattern_name == "OpenAI-style key":
        return candidate.startswith("sk-test-")
    return False


def findings_for_text(label: str, text: str, *, binary: bool = False) -> list[str]:
    findings: list[str] = []
    for name, pattern in PATTERNS.items():
        # Third-party TLS libraries intentionally embed public support contacts
        # (for example OpenSSL certificate contacts). Binary mode still checks
        # home paths and credential formats, which are the leak risks unique to
        # a compiled artifact.
        if binary and name == "email address":
            continue
        for match in pattern.finditer(text):
            candidate = match.group(0)
            if not is_allowed(candidate, name):
                findings.append(f"{label}: {name}")
                break
    return findings


def tracked_files() -> list[Path]:
    result = subprocess.run(["git", "ls-files", "-z"], check=True, capture_output=True)
    return [Path(item.decode()) for item in result.stdout.split(b"\0") if item]


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", action="append", default=[], help="additional release binary to scan as strings")
    args = parser.parse_args()
    findings: list[str] = []

    for path in tracked_files():
        if not path.is_file():
            continue
        if path.name == "Cargo.lock" or path.suffix.lower() in TEXT_SUFFIXES or path.name in {".gitignore", "LICENSE"}:
            try:
                text = path.read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            findings.extend(findings_for_text(path.as_posix(), text))

    for raw in args.binary:
        path = Path(raw)
        if not path.is_file():
            findings.append(f"{raw}: binary not found")
            continue
        # latin-1 maps every byte one-to-one, so this also inspects Mach-O strings.
        findings.extend(findings_for_text(raw, path.read_bytes().decode("latin-1"), binary=True))

    if findings:
        print("Public hygiene check failed:", file=sys.stderr)
        for finding in sorted(set(findings)):
            print(f"  - {finding}", file=sys.stderr)
        return 1

    print("Public hygiene check passed: no local home paths, emails, or credential patterns found.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
