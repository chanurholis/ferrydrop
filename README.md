# FerryDrop

Send files, text and links between Linux, iPhone, Mac, Windows and Android. No cloud and no account.

**[Website and downloads](https://chanurholis.github.io/ferrydrop/)**

> **Status: early development.** There are apps for Linux, Windows, macOS and Android. Those for Windows,
> macOS and Android were only tested on hosted machines and an emulator, not on real devices yet. See the
> [product requirements](docs/PRD.md) for the plan.

## Install on Ubuntu

Download the `.deb` files from the [releases page](https://github.com/chanurholis/ferrydrop/releases)
and install them. You can use one without the other.

```sh
sudo apt install ./FerryDrop_*_amd64.deb     # the desktop app
sudo apt install ./ferrydrop-cli_*_amd64.deb # the command line app
```

For other Linux systems, download the `.AppImage` file, make it executable and start it.

## Install on Windows

Download and open `FerryDrop_*_x64-setup.exe`. It does not need administrator rights. Windows warns you
about it, because the installer is not signed: a certificate costs money. To continue, select **More
info**, then **Run anyway**. You can compare the file with `SHA256SUMS` on the releases page first:

```powershell
Get-FileHash FerryDrop_*_x64-setup.exe
```

When Windows asks about the network, allow **private networks**. Without this, other devices cannot find
your computer.

The command line app is in `ferrydrop-cli_*_windows_x64.zip`.

## Install on macOS

FerryDrop needs a Mac with Apple Silicon. Open `FerryDrop_*_aarch64.dmg` and move the app to
**Applications**. macOS blocks the first start, because the app is not signed by a registered developer:
that costs money. To allow it, open **System Settings > Privacy & Security** and select **Open Anyway**.
You can compare the file with `SHA256SUMS` on the releases page first:

```sh
shasum -a 256 FerryDrop_*_aarch64.dmg
```

When macOS asks about devices on your local network, select **Allow**.

The command line app is in `ferrydrop-cli_*_macos_arm64.tar.gz`.

## Install on Android

FerryDrop needs Android 11 or later. Open `FerryDrop_*_android_arm64.apk` on the phone. Android asks
whether your browser or file manager may install apps, because this app does not come from the Play Store.

To send, open a photo or a file, select **Share**, then **FerryDrop**, and choose a device. To receive,
keep the app open. Files are saved in **Download/FerryDrop**. A transfer continues when the screen is off.

## iPhone and iPad

There is an app for iOS, but it only runs in the simulator for now. Apps for real devices need a
membership in the Apple Developer Program. Until then, use the [LocalSend](https://localsend.org) app on
the iPhone, or share with a browser. Both work with FerryDrop.

## Use the desktop app

The other device needs the FerryDrop or [LocalSend](https://localsend.org) app, and must be on the same
network.

- **Send:** drop files or folders on the window or write a text, then select a device. If the device needs a
  PIN, FerryDrop asks for it.
- **Receive:** the app asks before it saves files. It keeps running in the tray when you close the window,
  and shows a notification with the buttons Accept and Decline. You can change this in the settings.
- **Your own devices:** open the options of a device (**⋮**) and select **Accept files without asking** to
  trust it. FerryDrop remembers its certificate, not only its name, and warns you when another device uses
  the same name.
- **AirDrop on a Mac:** select **Share with AirDrop and other apps** to open the share sheet of macOS.
- **Hide:** turn off the switch at the top. Other devices cannot find you or send files to you.
- **Language:** FerryDrop speaks English and Indonesian. It uses the language of your system, and you can
  choose another one in the settings.
- **From the file manager:** right-click files in Thunar or Windows Explorer and select **Send to >
  FerryDrop**.
- **Small windows and phones:** the bar at the bottom switches between **Send**, **QR code** and
  **Activity**.
- **Share without an app:** select **Show QR code**, then scan the code with the other device. Its browser
  can download your files and send files back. The connection is not encrypted, so use this only in a
  network that you trust.

## Use the command line

```sh
ferrydrop list                                  # show nearby devices
ferrydrop send --to "My iPhone" photo.jpg       # send files or folders
ferrydrop send --to 192.168.1.20 --text "Hello" # send a text or a link
ferrydrop receive                               # wait for files, and ask before saving
ferrydrop doctor                                # find out why sharing does not work
```

Run `ferrydrop --help` to see all options and exit codes. With `--json`, every command writes one JSON
object per line, for scripts. The key `event` says what each line is about.

## How it works

| Way to share | Other device needs | Works on |
|---|---|---|
| App to app | FerryDrop or [LocalSend](https://localsend.org) | Any device on the same network |
| Browser | Nothing. Scan a QR code | Any device on the same network |
| Native AirDrop (planned) | Nothing. Set AirDrop to "Everyone for 10 Minutes" | Linux with a supported Wi-Fi card |

### About AirDrop on Linux

FerryDrop cannot use AirDrop on Linux yet. AirDrop uses a special Wi-Fi link that many Wi-Fi cards cannot
join, so it will need a supported card or USB adapter. Until then, share through the app or the browser. The
[requirements](docs/PRD.md#3-the-main-technical-limit) explain the details.

## Roadmap

| Version | Goal |
|---|---|
| 0.1.0 | Linux command line |
| 0.2.0 | Linux desktop app and browser sharing |
| 0.3.0 | Windows, macOS and Android apps, and Indonesian |
| 0.4.0 | Native AirDrop on Linux, with a supported USB adapter |
| 0.5.0 | iPhone app for real devices |
| 1.0.0 | Stable release |

## Contributing

Every change starts with an issue. Read [CONTRIBUTING.md](CONTRIBUTING.md) before you open a pull
request.

## License

[MIT](LICENSE). FerryDrop includes the Rust core of LocalSend, which uses the
[Apache-2.0](vendor/localsend/LICENSE) license. See [vendor/README.md](vendor/README.md).

AirDrop, iPhone and Mac are trademarks of Apple Inc. FerryDrop is an independent project and is not
connected to Apple.
