#!/usr/bin/env python3
"""Checks that FerryDrop works with the official LocalSend command line app.

Usage: localsend.py <ferrydrop program> <localsend-cli program>
"""

import hashlib
import os
import pty
import select
import subprocess
import sys
import tempfile
import time
from pathlib import Path

TIMEOUT = 40


def main() -> None:
    ferrydrop, localsend = (str(Path(program).resolve()) for program in sys.argv[1:3])
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        source = root / "photo.bin"
        source.write_bytes(os.urandom(8_000_000))

        receive_from_localsend(ferrydrop, localsend, root, source)
        send_to_localsend(ferrydrop, localsend, root, source)


def receive_from_localsend(ferrydrop: str, localsend: str, root: Path, source: Path) -> None:
    inbox = root / "ferrydrop-inbox"
    receiver = subprocess.Popen(
        [ferrydrop, "receive", "--yes", "--once", "--dir", inbox, "--config-dir", root / "ferrydrop"],
        stdout=subprocess.PIPE,
        text=True,
    )
    try:
        print(receiver.stdout.readline().strip())
        subprocess.run(
            [localsend, "--port", "53318", "send", "--to", "127.0.0.1", source],
            env=environment(root),
            check=True,
            timeout=TIMEOUT,
        )
        if receiver.wait(TIMEOUT) != 0:
            sys.exit("FerryDrop did not receive the file")
    finally:
        receiver.kill()
    compare(source, inbox / source.name)
    print("OK: LocalSend to FerryDrop")


def send_to_localsend(ferrydrop: str, localsend: str, root: Path, source: Path) -> None:
    inbox = root / "localsend-inbox"
    inbox.mkdir()
    # LocalSend only accepts files in an interactive terminal, so give it one and press "y".
    controller, terminal = pty.openpty()
    receiver = subprocess.Popen(
        [localsend, "--alias", "Official", "--port", "53318", "--destination", inbox],
        stdin=terminal,
        stdout=terminal,
        stderr=terminal,
        env=environment(root),
    )
    os.close(terminal)
    try:
        read_until(controller, "53318")
        sender = subprocess.Popen(
            [ferrydrop, "send", "--to", "127.0.0.1:53318", source, "--config-dir", root / "ferrydrop"]
        )
        read_until(controller, "Accept?")
        os.write(controller, b"y")
        read_until(controller, "Received 1 file")
        if sender.wait(TIMEOUT) != 0:
            sys.exit("FerryDrop did not send the file")
    finally:
        receiver.kill()
    compare(source, inbox / source.name)
    print("OK: FerryDrop to LocalSend")


def environment(root: Path) -> dict[str, str]:
    return {**os.environ, "HOME": str(root / "home"), "XDG_CONFIG_HOME": str(root / "home")}


def read_until(terminal: int, expected: str) -> None:
    output = ""
    end = time.monotonic() + TIMEOUT
    while expected not in output:
        ready, _, _ = select.select([terminal], [], [], max(0, end - time.monotonic()))
        if not ready:
            sys.exit(f"LocalSend did not show {expected!r}. It showed:\n{output}")
        output += os.read(terminal, 65536).decode(errors="replace")


def compare(first: Path, second: Path) -> None:
    hashes = [hashlib.sha256(path.read_bytes()).hexdigest() for path in (first, second)]
    if hashes[0] != hashes[1]:
        sys.exit(f"{second} is different from {first}")


if __name__ == "__main__":
    main()
