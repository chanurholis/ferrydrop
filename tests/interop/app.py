#!/usr/bin/env python3
"""Opens the installed app on a virtual screen and uses it with the keyboard only.

Usage: app.py <app program> <ferrydrop program> <folder for screenshots>

It needs an X server, a window manager, xdotool and ImageMagick.
"""

import os
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

APP_PORT = 53340
RECEIVER_PORT = 53341
TIMEOUT = 30


def main() -> None:
    app, ferrydrop = sys.argv[1:3]
    screenshots = Path(sys.argv[3])
    screenshots.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as folder:
        test = Test(app, ferrydrop, screenshots, Path(folder))
        test.send_text_from_app()
        test.receive_file_in_app()
        test.decline_file_in_app()
        test.receive_link_in_app()
        test.show_dark_theme()


class Test:
    def __init__(self, app: str, ferrydrop: str, screenshots: Path, root: Path) -> None:
        self.app = app
        self.ferrydrop = ferrydrop
        self.screenshots = screenshots
        self.root = root
        self.inbox = root / "inbox"
        self.inbox.mkdir()
        self.config = root / "config" / "ferrydrop"
        self.config.mkdir(parents=True)
        settings = f'device_name = "App"\ndownload_dir = "{self.inbox}"\nport = {APP_PORT}\n'
        (self.config / "settings.toml").write_text(settings)

        # Start the receiver first, so that it is the first device in the list.
        self.receiver = subprocess.Popen(
            [ferrydrop, "receive", "--yes", "--once", "--name", "Receiver", "--port", str(RECEIVER_PORT)]
            + ["--config-dir", root / "receiver", "--dir", root / "receiver-inbox"],
            stdout=subprocess.PIPE,
            text=True,
        )
        print(self.receiver.stdout.readline().strip())
        self.process = self.start_app({})

    def start_app(self, environment: dict[str, str]) -> subprocess.Popen:
        start = time.monotonic()
        process = subprocess.Popen(
            [self.app],
            env={
                **os.environ,
                "HOME": str(self.root),
                "XDG_CONFIG_HOME": str(self.root / "config"),
                "FERRYDROP_LOG": "debug",
                **environment,
            },
        )
        # The app goes online when the window has loaded.
        while not is_listening(APP_PORT):
            if process.poll() is not None or time.monotonic() - start > TIMEOUT:
                sys.exit("The app did not start")
            time.sleep(0.05)
        print(f"The window was ready after {time.monotonic() - start:.1f} seconds")
        window = output("xdotool", "search", "--sync", "--onlyvisible", "--name", "^FerryDrop$").split()[0]
        output("xdotool", "windowactivate", "--sync", window)
        time.sleep(1)
        return process

    def send_text_from_app(self) -> None:
        # Settings, the kind of content, the text, the PIN, "Search again", the first device.
        press("Tab", "Tab", "Right", "Tab")
        output("xdotool", "type", "Hello from the app")
        self.wait_for_devices()
        press("Tab", "Tab", "Tab")
        self.screenshot("1-send")
        press("Return")
        received, _ = self.receiver.communicate(timeout=TIMEOUT)
        self.screenshot("2-sent")
        expect("App: Hello from the app" in received, f"The receiver got: {received}")
        print("OK: sent a text")

    def wait_for_devices(self) -> None:
        # The first search takes a few seconds.
        time.sleep(6)

    def receive_file_in_app(self) -> None:
        source = self.root / "holiday photo.bin"
        source.write_bytes(os.urandom(3_000_000))
        sender = self.send(str(source))
        self.screenshot("3-offer")
        press("Tab", "Return")
        expect(sender.wait(TIMEOUT) == 0, "The file was not sent")
        expect((self.inbox / source.name).read_bytes() == source.read_bytes(), "The file is different")
        self.screenshot("4-received")
        print("OK: accepted a file")

    def decline_file_in_app(self) -> None:
        source = self.root / "unwanted.bin"
        source.write_bytes(b"x")
        sender = self.send(str(source))
        press("Escape")
        expect(sender.wait(TIMEOUT) == 3, "The sender was not told")
        expect(not (self.inbox / source.name).exists(), "The declined file was saved")
        print("OK: declined a file")

    def receive_link_in_app(self) -> None:
        sender = self.send("--text", "https://example.com/a?b=1")
        expect(sender.wait(TIMEOUT) == 0, "The link was not sent")
        self.screenshot("5-link")
        print("OK: received a link")

    def show_dark_theme(self) -> None:
        self.process.terminate()
        self.process.wait(TIMEOUT)
        self.process = self.start_app({"GTK_THEME": "Adwaita:dark"})
        self.screenshot("6-dark")
        self.process.terminate()
        self.process.wait(TIMEOUT)

    def send(self, *options: str) -> subprocess.Popen:
        process = subprocess.Popen(
            [self.ferrydrop, "send", "--to", f"127.0.0.1:{APP_PORT}", "--name", "Phone", "--port", "0"]
            + ["--config-dir", self.root / "sender", *options]
        )
        # Give the window time to show the offer.
        time.sleep(3)
        return process

    def screenshot(self, name: str) -> None:
        time.sleep(0.5)
        output("import", "-window", "root", str(self.screenshots / f"{name}.png"))


def press(*keys: str) -> None:
    for key in keys:
        output("xdotool", "key", key)
        time.sleep(0.15)


def output(*command: str) -> str:
    return subprocess.run(command, check=True, capture_output=True, text=True, timeout=TIMEOUT).stdout


def is_listening(port: int) -> bool:
    with socket.socket() as connection:
        return connection.connect_ex(("127.0.0.1", port)) == 0


def expect(condition: bool, problem: str) -> None:
    if not condition:
        sys.exit(problem)


if __name__ == "__main__":
    main()
