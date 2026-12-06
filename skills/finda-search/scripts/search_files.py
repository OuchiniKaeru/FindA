#!/usr/bin/env python3
"""FindA CLI を呼び出して検索結果を JSON で返す補助スクリプト。

検索エンジン自体は Rust 製 CLI にあり、このスクリプトは起動・JSON パース・
エラー整形のみを行う。Python が使えない環境では CLI を直接実行する。
シェル経由の文字列連結を使わず、引数配列で CLI を実行する。
"""

import argparse
import json
import os
import shutil
import subprocess
import sys


def resolve_cli(explicit: str | None) -> str | None:
    if explicit:
        return explicit
    return os.environ.get("FINDA_CLI") or shutil.which("finda")


def build_command(cli: str, args: argparse.Namespace) -> list[str]:
    command = [
        cli,
        "search",
        args.query,
        "--json",
        "--limit",
        str(args.limit),
        "--offset",
        str(args.offset),
    ]
    if args.mode:
        command += ["--mode", args.mode]
    if args.root:
        command += ["--root", args.root]
    if args.extension:
        command += ["--extension", args.extension]
    if args.type:
        command += ["--type", args.type]
    if args.case_sensitive:
        command.append("--case-sensitive")
    if args.content:
        command.append("--content")
    return command


def emit(payload: dict) -> None:
    print(json.dumps(payload, ensure_ascii=False))


def main() -> int:
    parser = argparse.ArgumentParser(description="Search files via FindA CLI")
    parser.add_argument("--query", required=True, help="search text (* for all)")
    parser.add_argument("--mode", choices=["index", "live", "auto"], default=None)
    parser.add_argument("--root", default=None, help="search root (required for live mode)")
    parser.add_argument("--extension", default=None, help="extension without leading dot")
    parser.add_argument("--type", dest="type", choices=["file", "directory", "all"], default=None)
    parser.add_argument("--case-sensitive", action="store_true")
    parser.add_argument("--content", action="store_true", help="search file contents")
    parser.add_argument("--limit", type=int, default=100)
    parser.add_argument("--offset", type=int, default=0)
    parser.add_argument("--finda", default=None, help="path to finda executable")
    args = parser.parse_args()

    cli = resolve_cli(args.finda)
    if cli is None:
        emit({
            "success": False,
            "error": {"code": "CLI_NOT_FOUND", "message": "finda CLI was not found"},
            "results": [],
        })
        return 1

    try:
        process = subprocess.run(
            build_command(cli, args),
            capture_output=True,
            text=True,
            shell=False,
            check=False,
        )
    except OSError as error:
        emit({
            "success": False,
            "error": {"code": "CLI_EXEC_FAILED", "message": str(error)},
            "results": [],
        })
        return 1

    try:
        envelope = json.loads(process.stdout)
    except json.JSONDecodeError as error:
        emit({
            "success": False,
            "error": {
                "code": "INVALID_JSON",
                "message": f"failed to parse CLI output: {error}; stderr: {process.stderr.strip()}",
            },
            "results": [],
        })
        return 1

    if not envelope.get("success", False):
        emit({
            "success": False,
            "error": envelope.get("error") or {"code": "UNKNOWN", "message": "CLI returned an error"},
            "results": [],
        })
        return 1

    data = envelope.get("data") or {}
    emit({
        "success": True,
        "results": data.get("results", []),
        "total": data.get("total", 0),
        "mode": data.get("mode"),
    })
    return 0


if __name__ == "__main__":
    sys.exit(main())
