#!/usr/bin/env python3
"""Opens the installed app on a virtual screen and uses it with the keyboard only.

Usage: app.py <app program> <ferrydrop program> <folder for screenshots>

It needs an X server, a window manager, D-Bus, xdotool, ImageMagick and the Python bindings of
GLib and AT-SPI.
"""

import os
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, Gio, GLib  # noqa: E402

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
        test.read_window_like_a_screen_reader()
        test.use_narrow_window()
        test.receive_with_closed_window()
        test.open_file_from_file_manager()
        test.trust_device_and_receive_folders()
        test.show_dark_theme_in_indonesian()
        test.hide_device()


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
        # The switch, the settings, the kind of content, the text, "Search again", the first device.
        press("Tab", "Tab", "Tab", "Right", "Tab")
        output("xdotool", "type", "Hello from the app")
        self.wait_for_devices()
        press("Tab", "Tab")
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

    def read_window_like_a_screen_reader(self) -> None:
        names = self.controls()
        for name in ("Settings", "Text or link to send", "Show QR code", "Copy", "Show in folder"):
            expect(name in names, f"A screen reader cannot find {name!r}, only {names}")
        expect("QR code" not in names, "A wide window has a bar for its views")
        print(f"OK: a screen reader can read {len(names)} controls")

    def use_narrow_window(self) -> None:
        window = output("xdotool", "getactivewindow").strip()
        geometry = output("xdotool", "getwindowgeometry", "--shell", window)
        size = dict(line.split("=", 1) for line in geometry.split())
        output("xdotool", "windowsize", "--sync", window, "380", "700")
        time.sleep(1)
        # The window shows what arrived, because the user accepted a file.
        views = {"Activity": "Clear finished", "QR code": "Show QR code", "Send": "Text or link to send"}
        for view, control in views.items():
            self.press_control(view)
            names = self.controls()
            visible = [name for name in views.values() if name in names]
            expect(visible == [control], f"The view {view!r} shows {names}")
            self.screenshot(f"5-narrow-{view.lower().replace(' ', '-')}")
        output("xdotool", "windowsize", "--sync", window, size["WIDTH"], size["HEIGHT"])
        time.sleep(1)
        print("OK: used a narrow window")

    def controls(self) -> list[str]:
        """Returns the names of everything that a screen reader can use, and checks that each has one."""
        names = []
        for element in self.elements():
            names.append(element.get_name())
            expect(names[-1] != "", f"A {element.get_role_name()} has no name. The others are {names}")
        return names

    def press_control(self, name: str) -> None:
        for element in self.elements():
            if element.get_name() == name:
                element.do_action(0)
                time.sleep(0.5)
                return
        sys.exit(f"There is no control with the name {name!r}")

    def elements(self) -> list[Atspi.Accessible]:
        controls = {
            Atspi.Role.CHECK_BOX,
            Atspi.Role.COMBO_BOX,
            Atspi.Role.ENTRY,
            Atspi.Role.LINK,
            Atspi.Role.PUSH_BUTTON,
            Atspi.Role.RADIO_BUTTON,
        }
        Atspi.init()
        found = []
        waiting = [Atspi.get_desktop(0)]
        while waiting:
            element = waiting.pop()
            waiting += filter(None, map(element.get_child_at_index, range(element.get_child_count())))
            if element.get_role() in controls:
                found.append(element)
        return found

    def receive_with_closed_window(self) -> None:
        notifications = Notifications()
        press("alt+F4")
        time.sleep(1)
        expect(self.process.poll() is None, "Closing the window ended the app")
        expect(not self.is_window_visible(), "The window is still visible")

        source = self.root / "in the background.bin"
        source.write_bytes(os.urandom(100_000))
        sender = self.send(str(source))
        expect(sender.wait(TIMEOUT) == 0, "The notification did not accept the file")
        expect((self.inbox / source.name).read_bytes() == source.read_bytes(), "The file is different")
        titles = notifications.titles()
        expect(titles[0] == "Phone wants to send 1 file", f"The notifications were: {titles}")
        print("OK: accepted a file in a notification while the window was closed")

    def open_file_from_file_manager(self) -> None:
        entry = Path("/usr/share/Thunar/sendto/ferrydrop.desktop").read_text()
        expect("Exec=ferrydrop-app %F" in entry, "Thunar does not know FerryDrop")
        source = self.root / "from Thunar.txt"
        source.write_text("hello")
        # A second start hands the file to the running app, and shows its window again.
        output(self.app, str(source))
        time.sleep(1)
        expect(self.is_window_visible(), "The window did not open again")
        self.screenshot("6-file-manager")
        print("OK: opened a file from the file manager")

    def trust_device_and_receive_folders(self) -> None:
        folder = self.root / "photos"
        (folder / "2026").mkdir(parents=True)
        (folder / "2026" / "beach.jpg").write_bytes(b"beach")
        sender = self.send(str(folder))
        # "Decline" has the focus. Then come "Accept" and "Always accept files from this device".
        press("Tab", "Tab", "space")
        self.screenshot("7-trust")
        press("shift+Tab", "Return")
        expect(sender.wait(TIMEOUT) == 0, "The folder was not sent")
        expect((self.inbox / "photos" / "2026" / "beach.jpg").read_bytes() == b"beach", "The folder is different")
        expect('name = "Phone"' in (self.config / "trusted.toml").read_text(), "The device is not trusted")

        source = self.root / "from a trusted device.txt"
        source.write_text("hello")
        sender = self.send(str(source))
        expect(sender.wait(TIMEOUT) == 0, "The app asked about a trusted device")
        expect((self.inbox / source.name).read_text() == "hello", "The file is different")
        print("OK: received a folder, and a file from a trusted device")

    def hide_device(self) -> None:
        self.process = self.start_app({})
        # The first element is the switch.
        press("Tab", "space")
        for _ in range(TIMEOUT):
            if not is_listening(APP_PORT):
                break
            time.sleep(1)
        expect(not is_listening(APP_PORT), "Other devices can still reach this device")
        self.screenshot("9-hidden")
        self.process.terminate()
        self.process.wait(TIMEOUT)
        print("OK: hid this device")

    def is_window_visible(self) -> bool:
        search = ["xdotool", "search", "--onlyvisible", "--name", "^FerryDrop$"]
        return subprocess.run(search, capture_output=True, timeout=TIMEOUT).returncode == 0

    def show_dark_theme_in_indonesian(self) -> None:
        self.process.terminate()
        self.process.wait(TIMEOUT)
        with (self.config / "settings.toml").open("a") as settings:
            settings.write('language = "indonesian"\n')
        self.process = self.start_app({"GTK_THEME": "Adwaita:dark"})
        self.screenshot("8-dark-indonesian")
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


class Notifications:
    """Shows no notifications, but presses "Accept" in every one that has this button."""

    INTERFACE = """
    <node><interface name="org.freedesktop.Notifications">
      <method name="GetCapabilities"><arg type="as" direction="out"/></method>
      <method name="GetServerInformation">
        <arg type="s" direction="out"/><arg type="s" direction="out"/>
        <arg type="s" direction="out"/><arg type="s" direction="out"/>
      </method>
      <method name="CloseNotification"><arg type="u" direction="in"/></method>
      <method name="Notify">
        <arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="s" direction="in"/>
        <arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="as" direction="in"/>
        <arg type="a{sv}" direction="in"/><arg type="i" direction="in"/>
        <arg type="u" direction="out"/>
      </method>
      <signal name="ActionInvoked"><arg type="u"/><arg type="s"/></signal>
      <signal name="NotificationClosed"><arg type="u"/><arg type="u"/></signal>
    </interface></node>"""
    NAME = "org.freedesktop.Notifications"
    PATH = "/org/freedesktop/Notifications"

    def __init__(self) -> None:
        self.received: list[tuple[str, list[str]]] = []
        ready = threading.Event()
        threading.Thread(target=self.run, args=(ready,), daemon=True).start()
        expect(ready.wait(TIMEOUT), "The notification service did not start")

    def titles(self) -> list[str]:
        return [title for title, _ in self.received]

    def run(self, ready: threading.Event) -> None:
        context = GLib.MainContext.new()
        context.push_thread_default()
        connection = Gio.bus_get_sync(Gio.BusType.SESSION)
        interface = Gio.DBusNodeInfo.new_for_xml(self.INTERFACE).interfaces[0]
        connection.register_object(self.PATH, interface, self.call, None, None)
        flags = Gio.BusNameOwnerFlags.NONE
        Gio.bus_own_name_on_connection(connection, self.NAME, flags, lambda *_: ready.set(), None)
        GLib.MainLoop.new(context, False).run()

    def call(self, connection, _sender, _path, _interface, method, parameters, invocation) -> None:
        if method == "GetCapabilities":
            invocation.return_value(GLib.Variant("(as)", (["actions", "body"],)))
        elif method == "GetServerInformation":
            invocation.return_value(GLib.Variant("(ssss)", ("Test", "FerryDrop", "1", "1.2")))
        elif method == "Notify":
            _, _, _, title, _, actions, _, _ = parameters.unpack()
            self.received.append((title, actions))
            number = len(self.received)
            invocation.return_value(GLib.Variant("(u)", (number,)))
            if "accept" in actions:
                # The app needs a moment to wait for the answer.
                source = GLib.timeout_source_new(500)
                source.set_callback(lambda *_: self.accept(connection, number))
                source.attach(GLib.MainContext.get_thread_default())
        else:
            invocation.return_value(None)

    def accept(self, connection, number: int) -> bool:
        for signal, values in [
            ("ActionInvoked", GLib.Variant("(us)", (number, "accept"))),
            ("NotificationClosed", GLib.Variant("(uu)", (number, 2))),
        ]:
            connection.emit_signal(None, self.PATH, self.NAME, signal, values)
        return GLib.SOURCE_REMOVE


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
