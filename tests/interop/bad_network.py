#!/usr/bin/env python3
"""Sends 100 times through a bad network, and measures the speed in a good one.

Usage: bad_network.py <ferrydrop program>

It needs root, `iperf3` and `tc`, because it creates two small networks inside this computer. The
limits come from the requirements in docs/PRD.md.
"""

import filecmp
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

TRANSFERS = 100
MIN_SUCCESSFUL = 95
MIN_SPEED = 0.8
RECEIVER = "10.53.0.2"
# A crowded Wi-Fi network: slow, with changing delays and lost packets.
BAD_NETWORK = "delay 10ms 5ms loss 0.5% rate 100mbit"
GOOD_NETWORK = "rate 1gbit limit 20000"


def main() -> None:
    ferrydrop = str(Path(sys.argv[1]).resolve())
    # The files are kept in memory, so that a slow disk does not change the result.
    with tempfile.TemporaryDirectory(dir="/dev/shm") as folder:
        root = Path(folder)
        try:
            create_networks()
            receiver = subprocess.Popen(
                [*inside("right"), ferrydrop, "receive", "--yes", "--name", "Right"]
                + ["--config-dir", root / "right", "--dir", root / "inbox"],
                stdout=subprocess.DEVNULL,
            )
            time.sleep(2)
            send = [*inside("left"), ferrydrop, "send", "--json", "--to", RECEIVER, "--name", "Left"]
            send += ["--config-dir", str(root / "left")]
            send_often(send, root)
            measure_speed(send, root)
            receiver.terminate()
            receiver.wait(30)
        finally:
            for side in ("left", "right"):
                subprocess.run(["ip", "netns", "delete", side], check=False)


def create_networks() -> None:
    for side in ("left", "right"):
        run("ip", "netns", "add", side)
    run(*"ip link add to-right netns left type veth peer name to-left netns right".split())
    for side, address, link in (("left", "10.53.0.1/24", "to-right"), ("right", f"{RECEIVER}/24", "to-left")):
        run("ip", "-n", side, "address", "add", address, "dev", link)
        run("ip", "-n", side, "link", "set", "lo", "up")
        run("ip", "-n", side, "link", "set", link, "up")
        run(*f"tc -n {side} qdisc add dev {link} root netem {BAD_NETWORK}".split())


def send_often(send: list[str], root: Path) -> None:
    begin = time.monotonic()
    problems = []
    for number in range(TRANSFERS):
        source, options = content(root, number)
        result = subprocess.run([*send, *options], capture_output=True, text=True, timeout=120)
        if result.returncode != 0:
            problems.append(f"{number}: {result.stdout.splitlines()[-1:]} {result.stderr}")
        elif source and not is_same(source, root / "inbox" / source.name):
            problems.append(f"{number}: {source.name} is different")
    successful = TRANSFERS - len(problems)
    print(*problems, sep="\n")
    print(f"{successful} of {TRANSFERS} transfers worked, in {time.monotonic() - begin:.0f} seconds")
    expect(successful >= MIN_SUCCESSFUL, "Too many transfers failed")


def content(root: Path, number: int) -> tuple[Path | None, list[str]]:
    """Returns a text, a small file, a folder or a larger file."""
    source = root / f"content-{number}"
    match number % 4:
        case 0:
            return None, ["--text", f"Message {number}"]
        case 1:
            source.write_bytes(os.urandom(10_000))
        case 2:
            for file in range(20):
                path = source / f"folder-{file % 3}" / f"{file}.bin"
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(os.urandom(5_000))
        case _:
            source.write_bytes(os.urandom(2_000_000))
    return source, [str(source)]


def is_same(source: Path, copy: Path) -> bool:
    if not source.is_dir():
        return copy.is_file() and filecmp.cmp(source, copy, shallow=False)
    names = [path.relative_to(source) for path in source.rglob("*") if path.is_file()]
    _, different, missing = filecmp.cmpfiles(source, copy, names, shallow=False)
    return not different and not missing


def measure_speed(send: list[str], root: Path) -> None:
    for side, link in (("left", "to-right"), ("right", "to-left")):
        run(*f"tc -n {side} qdisc replace dev {link} root netem {GOOD_NETWORK}".split())

    server = subprocess.Popen([*inside("right"), "iperf3", "--server", "--one-off"], stdout=subprocess.DEVNULL)
    time.sleep(1)
    report = json.loads(run(*inside("left"), "iperf3", "--client", RECEIVER, "--time", "5", "--json"))
    server.wait(30)
    possible = report["end"]["sum_received"]["bits_per_second"] / 8

    source = root / "large.bin"
    with source.open("wb") as file:
        for _ in range(600):
            file.write(os.urandom(1_000_000))
    events = [json.loads(line) for line in run(*send, str(source)).splitlines()]
    reached = [event for event in events if event["event"] == "transfer"][-1]["transfer"]["bytes_per_second"]
    expect(is_same(source, root / "inbox" / source.name), "The large file is different")

    print(f"Speed: {reached / 1e6:.0f} MB/s of {possible / 1e6:.0f} MB/s, {reached / possible:.0%}")
    expect(reached >= MIN_SPEED * possible, "Sending is too slow")


def inside(side: str) -> list[str]:
    return ["ip", "netns", "exec", side]


def run(*command: str) -> str:
    result = subprocess.run(command, capture_output=True, text=True, timeout=180)
    expect(result.returncode == 0, f"{' '.join(command)}: {result.stdout[-500:]}{result.stderr}")
    return result.stdout


def expect(condition: bool, message: str) -> None:
    if not condition:
        sys.exit(f"Failed: {message}")


if __name__ == "__main__":
    main()
