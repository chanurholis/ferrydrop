#!/usr/bin/env python3
"""Uses the app on an Android emulator: it receives files from this computer, and shares a photo to it.

Usage: android.py <apk file> <ferrydrop program> <folder for screenshots>

It needs `adb` and a running emulator. The emulator reaches this computer as 10.0.2.2, and this
computer reaches the app through a port that `adb` forwards.
"""

import hashlib
import os
import re
import shlex
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ElementTree
from pathlib import Path

PACKAGE = "io.github.chanurholis.ferrydrop"
ACTIVITY = f"{PACKAGE}/.MainActivity"
DOWNLOADS = "/storage/emulated/0/Download/FerryDrop"
FORWARDED_PORT = 53340
RECEIVER_PORT = 53341
TIMEOUT = 60


def main() -> None:
    sys.stdout.reconfigure(line_buffering=True)
    apk, ferrydrop = sys.argv[1:3]
    screenshots = Path(sys.argv[3])
    screenshots.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as folder:
        test = Test(ferrydrop, screenshots, Path(folder))
        try:
            test.start_app(apk)
            test.receive_file()
            test.receive_with_screen_off()
            test.share_photo()
        except BaseException:
            test.screenshot("problem")
            print(adb("logcat", "-d", "--pid", adb("shell", "pidof", PACKAGE).strip()))
            raise
        finally:
            # The emulator does not stop while a program from this test is still running.
            for process in test.processes:
                process.kill()


class Test:
    def __init__(self, ferrydrop: str, screenshots: Path, root: Path) -> None:
        self.ferrydrop = ferrydrop
        self.screenshots = screenshots
        self.root = root
        self.processes: list[subprocess.Popen] = []

    def start_app(self, apk: str) -> None:
        # This also grants the permissions that the app asks for.
        adb("install", "-g", apk)
        adb("forward", f"tcp:{FORWARDED_PORT}", "tcp:53317")
        adb("shell", "am", "start", "-W", "-n", ACTIVITY)
        begin = time.monotonic()
        while self.send("--text", "Hello from the computer").wait(TIMEOUT) != 0:
            expect(time.monotonic() - begin < TIMEOUT, "The app did not go online")
            time.sleep(2)
        find("Hello from the computer")
        self.screenshot("1-text")
        print("OK: the app received a text")

    def receive_file(self) -> None:
        source = self.root / "from the computer.bin"
        source.write_bytes(os.urandom(2_000_000))
        sender = self.send(str(source))
        accept = find("Accept")
        self.screenshot("2-offer")
        tap(accept)
        expect(sender.wait(TIMEOUT) == 0, "The file was not sent")
        self.expect_in_downloads(source)
        print("OK: the app received a file")

    def receive_with_screen_off(self) -> None:
        source = self.root / "long.bin"
        with source.open("wb") as file:
            for _ in range(600):
                file.write(os.urandom(1_000_000))
        sender = self.send(str(source))
        tap(find("Accept"))
        time.sleep(1)
        adb("shell", "input", "keyevent", "KEYCODE_SLEEP")
        services = adb("shell", "dumpsys", "activity", "services", PACKAGE)
        expect(sender.poll() is None, "The transfer was too fast for this test")
        expect("isForeground=true" in services, f"Android can stop the transfer: {services}")
        expect(sender.wait(5 * TIMEOUT) == 0, "The transfer did not survive")
        self.expect_in_downloads(source)
        time.sleep(3)
        services = adb("shell", "dumpsys", "activity", "services", PACKAGE)
        expect("TransferService" not in services, "The service still runs after the transfer")
        adb("shell", "input", "keyevent", "KEYCODE_WAKEUP")
        adb("shell", "wm", "dismiss-keyguard")
        print("OK: the transfer continued while the screen was off")

    def share_photo(self) -> None:
        photo = self.root / "photo.png"
        adb_to_file(photo, "exec-out", "screencap", "-p")
        adb("push", str(photo), "/sdcard/Pictures/photo.png")
        adb("shell", "content", "call", "--uri", "content://media", "--method", "scan_volume", "--arg", "external_primary")
        images = "content://media/external/images/media"
        rows = adb("shell", "content", "query", "--uri", images, "--projection", "_id:_display_name")
        number = re.search(r"_id=(\d+), _display_name=photo\.png", rows)
        expect(number is not None, f"The photo is not in the gallery: {rows}")

        inbox = self.root / "inbox"
        receiver = self.run(
            *["receive", "--yes", "--once", "--name", "Computer", "--port", str(RECEIVER_PORT)],
            *["--config-dir", self.root / "receiver", "--dir", inbox],
        )
        started = adb(
            # Android only gives access to the photo if it is also the data of the intent. Photo apps get
            # this from Android itself, but `am` does not.
            *["shell", "am", "start", "-W", "-a", "android.intent.action.SEND", "-t", "image/png"],
            *["-d", f"{images}/{number[1]}"],
            *["--eu", "android.intent.extra.STREAM", f"{images}/{number[1]}"],
            *["--grant-read-uri-permission", "-n", ACTIVITY],
        )
        expect("Status: ok" in started, f"The app did not open the photo: {started}")
        find("photo.png")
        # The emulator is not in the network of this computer, so it cannot find it.
        tap(find("Add by IP address"))
        # Android does not tell this test the names of input fields. This one is to the left of its button.
        button = find("Add")
        tap((button[0] // 2, button[1]))
        adb("shell", "input", "text", f"10.0.2.2:{RECEIVER_PORT}")
        tap(find("Add"))
        device = find("Send to Computer")
        self.screenshot("3-share")
        tap(device)
        expect(receiver.wait(TIMEOUT) == 0, "The computer did not receive the photo")
        expect((inbox / "photo.png").read_bytes() == photo.read_bytes(), "The photo is different")
        self.screenshot("4-shared")
        print("OK: shared a photo from the gallery with the computer")

    def send(self, *options: str) -> subprocess.Popen:
        return self.run(
            *["send", "--to", f"127.0.0.1:{FORWARDED_PORT}", "--name", "Computer", "--port", "0"],
            *["--config-dir", self.root / "sender", *options],
        )

    def run(self, *options: str | Path) -> subprocess.Popen:
        process = subprocess.Popen([self.ferrydrop, *options])
        self.processes.append(process)
        return process

    def expect_in_downloads(self, source: Path) -> None:
        # Copying a large file back can overload the emulator, so compare checksums.
        saved = adb("shell", "sha256sum", shlex.quote(f"{DOWNLOADS}/{source.name}"))
        with source.open("rb") as file:
            checksum = hashlib.file_digest(file, "sha256").hexdigest()
        expect(saved.split()[:1] == [checksum], f"The file is different: {saved}")

    def screenshot(self, name: str) -> None:
        adb_to_file(self.screenshots / f"{name}.png", "exec-out", "screencap", "-p")


def find(text: str) -> tuple[int, int]:
    """Waits for a text on the screen and returns its position. It scrolls to find it."""
    begin = time.monotonic()
    seen: set[str] = set()
    while time.monotonic() - begin < TIMEOUT:
        found = read_screen()
        seen.update(found)
        if text in found:
            return found[text]
        # On a slow emulator, other apps can stop responding. Their dialogs cover this one.
        frozen = next((label for label in found if label.endswith("isn't responding")), None)
        if frozen:
            expect("FerryDrop" not in frozen, frozen)
            tap(found["Close app"])
        elif time.monotonic() - begin > 10:
            # Down for ten seconds, then up again, because the text can appear above.
            down = int(time.monotonic() - begin) // 10 % 2 == 1
            start, end = ("1500", "900") if down else ("900", "1500")
            adb("shell", "input", "swipe", "500", start, "500", end, "300")
        time.sleep(1)
    sys.exit(f"Failed: {text!r} is not on the screen, only {sorted(seen)}")


def read_screen() -> dict[str, tuple[int, int]]:
    """Returns the texts on the screen with their positions."""
    dump = adb("exec-out", "uiautomator", "dump", "/dev/tty")
    start, end = dump.find("<?xml"), dump.rfind("</hierarchy>")
    found: dict[str, tuple[int, int]] = {}
    if start < 0 or end < 0:
        return found
    for node in ElementTree.fromstring(dump[start : end + len("</hierarchy>")]).iter("node"):
        left, top, right, bottom = map(int, re.findall(r"-?\d+", node.get("bounds", "0 0 0 0")))
        # Only the edge of something that is not on the screen.
        if bottom - top <= 10:
            continue
        for label in (node.get("text"), node.get("content-desc")):
            if label:
                found.setdefault(label, ((left + right) // 2, (top + bottom) // 2))
    return found


def tap(position: tuple[int, int]) -> None:
    adb("shell", "input", "tap", *map(str, position))


def adb(*options: str) -> str:
    result = subprocess.run(["adb", *options], capture_output=True, text=True, timeout=3 * TIMEOUT)
    expect(result.returncode == 0, f"adb {' '.join(options)}: {result.stdout}{result.stderr}")
    return result.stdout


def adb_to_file(path: Path, *options: str) -> None:
    with path.open("wb") as file:
        subprocess.run(["adb", *options], stdout=file, timeout=TIMEOUT, check=True)


def expect(condition: bool, message: str) -> None:
    if not condition:
        sys.exit(f"Failed: {message}")


if __name__ == "__main__":
    main()
