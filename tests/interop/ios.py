#!/usr/bin/env python3
"""Sends a text and a file to the app in the iOS simulator, which shares the network of this Mac.

Usage: ios.py <app folder> <ferrydrop program> <folder for screenshots>
"""

import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

PACKAGE = "io.github.chanurholis.ferrydrop"
APP_PORT = 53317
TIMEOUT = 60
# A simulator that has just started is busy for some minutes.
START_TIMEOUT = 4 * TIMEOUT


def main() -> None:
    sys.stdout.reconfigure(line_buffering=True)
    app, ferrydrop = sys.argv[1:3]
    screenshots = Path(sys.argv[3])
    screenshots.mkdir(parents=True, exist_ok=True)
    start_simulator()
    simctl("install", "booted", app)
    with tempfile.TemporaryDirectory() as folder:
        log = Path(folder) / "app.log"
        try:
            sender = Sender(ferrydrop, Path(folder))
            launch(log)
            identity = sender.send("--text", "Hello from the computer")
            screenshot(screenshots / "1-text.png")
            print("OK: the app received a text")

            data = Path(simctl("get_app_container", "booted", PACKAGE, "data").strip())
            trusted = data / "Library" / "Application Support" / "ferrydrop" / "trusted.toml"
            trusted.write_text(f'[[devices]]\nid = "{identity}"\nname = "Computer"\n')
            simctl("terminate", "booted", PACKAGE)
            launch(log)
            sender.send("README.md")
            copy = data / "Documents" / "README.md"
            expect(copy.read_bytes() == Path("README.md").read_bytes(), "The file is different")
            screenshot(screenshots / "2-file.png")
            print("OK: the app received a file from a device that it trusts")
        except BaseException:
            screenshot(screenshots / "problem.png")
            print(log.read_text(errors="replace") if log.exists() else "The app wrote no log")
            raise


def start_simulator() -> None:
    devices = json.loads(simctl("list", "devices", "available", "--json"))["devices"]
    phones = [phone for group in devices.values() for phone in group if phone["name"].startswith("iPhone")]
    expect(bool(phones), "There is no simulator for iPhones")
    simctl("bootstatus", phones[-1]["udid"], "-b")
    print(f"Started {phones[-1]['name']}")


def launch(log: Path) -> None:
    os.environ["SIMCTL_CHILD_FERRYDROP_LOG"] = "debug"
    simctl("launch", f"--stdout={log}", f"--stderr={log}", "booted", PACKAGE)


class Sender:
    def __init__(self, ferrydrop: str, config: Path) -> None:
        self.command = [ferrydrop, "send", "--json", "--to", f"127.0.0.1:{APP_PORT}"]
        self.command += ["--name", "Computer", "--port", "0", "--config-dir", str(config)]

    def send(self, *options: str) -> str:
        """Sends something as soon as the app is ready, and returns the identity of this device."""
        begin = time.monotonic()
        while True:
            result = subprocess.run([*self.command, *options], capture_output=True, text=True, timeout=TIMEOUT)
            if result.returncode == 0:
                events = [json.loads(line) for line in result.stdout.splitlines()]
                return next(event["id"] for event in events if event["event"] == "ready")
            expect(time.monotonic() - begin < START_TIMEOUT, f"Sending failed: {result.stdout}{result.stderr}")
            time.sleep(1)


def simctl(*options: str) -> str:
    result = subprocess.run(["xcrun", "simctl", *options], capture_output=True, text=True, timeout=300)
    expect(result.returncode == 0, f"simctl {' '.join(options)}: {result.stderr}")
    return result.stdout


def screenshot(path: Path) -> None:
    time.sleep(2)
    subprocess.run(["xcrun", "simctl", "io", "booted", "screenshot", str(path)], check=False, timeout=TIMEOUT)


def expect(condition: bool, message: str) -> None:
    if not condition:
        sys.exit(f"Failed: {message}")


if __name__ == "__main__":
    main()
