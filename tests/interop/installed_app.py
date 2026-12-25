#!/usr/bin/env python3
"""Sends a text and a file to the installed app, without using its window.

Usage: installed_app.py <app program> <sender command>...

The sender command is `ferrydrop`, or a command that runs it in another system, such as
`wsl ferrydrop`. This test replaces the settings of the user, so it only runs in GitHub Actions.
"""

import json
import os
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

APP_PORT = 53340
TIMEOUT = 60


def main() -> None:
    if os.environ.get("CI") != "true":
        sys.exit("This test replaces your settings. It only runs in GitHub Actions.")
    app, sender = sys.argv[1], sys.argv[2:]
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        inbox = Path(folder) / "inbox"
        config = config_folder()
        config.mkdir(parents=True, exist_ok=True)
        settings = {"device_name": "App", "download_dir": str(inbox), "port": APP_PORT}
        write_toml(config / "settings.toml", settings)

        process = start(app)
        try:
            # The first run only shows who the sender is, because the app does not trust it yet.
            identity = send(sender, "--text", "Hello")["id"]
            print(f"OK: the app received a text from {identity[:8]}")
        finally:
            process.terminate()
            process.wait(TIMEOUT)

        (config / "trusted.toml").write_text(f'[[devices]]\nid = "{identity}"\nname = "Sender"\n')
        process = start(app)
        try:
            send(sender, "README.md")
            same = (inbox / "README.md").read_bytes() == Path("README.md").read_bytes()
            expect(same, "The file is different")
            print("OK: the app received a file from a device that it trusts")
        finally:
            process.terminate()
            process.wait(TIMEOUT)


def config_folder() -> Path:
    if sys.platform == "win32":
        return Path(os.environ["APPDATA"]) / "ferrydrop" / "config"
    if sys.platform == "darwin":
        return Path.home() / "Library" / "Application Support" / "ferrydrop"
    return Path.home() / ".config" / "ferrydrop"


def write_toml(path: Path, values: dict[str, str | int]) -> None:
    # Strings in JSON are also valid in TOML.
    path.write_text("".join(f"{key} = {json.dumps(value)}\n" for key, value in values.items()))


def start(app: str) -> subprocess.Popen:
    process = subprocess.Popen([app], env={**os.environ, "FERRYDROP_LOG": "debug"})
    begin = time.monotonic()
    # The app goes online when the window has loaded.
    while not is_listening(APP_PORT):
        expect(process.poll() is None, "The app stopped")
        expect(time.monotonic() - begin < TIMEOUT, "The app did not go online")
        time.sleep(0.1)
    print(f"The window was ready after {time.monotonic() - begin:.1f} seconds")
    return process


def send(sender: list[str], *options: str) -> dict[str, str]:
    """Sends something to the app, and returns who the sender is."""
    command = [*sender, "send", "--json", "--name", "Sender", "--port", "0"]
    command += ["--to", f"127.0.0.1:{APP_PORT}", *options]
    result = subprocess.run(command, capture_output=True, text=True, timeout=TIMEOUT)
    expect(result.returncode == 0, f"Sending failed: {result.stdout}{result.stderr}")
    events = [json.loads(line) for line in result.stdout.splitlines()]
    return next(event for event in events if event["event"] == "ready")


def is_listening(port: int) -> bool:
    with socket.socket() as connection:
        connection.settimeout(0.5)
        return connection.connect_ex(("127.0.0.1", port)) == 0


def expect(condition: bool, message: str) -> None:
    if not condition:
        sys.exit(f"Failed: {message}")


if __name__ == "__main__":
    main()
