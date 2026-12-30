# FerryDrop: Product Requirements Document

| | |
|---|---|
| Status | Draft, ready for review |
| Version | 1.0 |
| Date | 2026-12-25 |
| First target | Xubuntu (Ubuntu 26.04, XFCE, X11) on a MacBookPro12,1 |

FerryDrop is a working name. It must not contain "AirDrop", which is an Apple trademark.

## 1. Summary

FerryDrop is an app for sending files, text and links between nearby devices, without a cloud
service or an account. It runs on Linux, macOS, Windows, Android and iOS from one Rust codebase.

It is built for Linux first, because Linux has no built-in way to share with Apple devices.

FerryDrop reaches other devices in three ways:

1. **App to app** over the local network. It uses the open LocalSend protocol, so it also works with
   devices that already have the LocalSend app.
2. **Browser**. A phone or computer without any app scans a QR code and uses a web page.
3. **Native AirDrop** on Linux, for iPhones, iPads and Macs with nothing installed. This needs a
   supported Wi-Fi card.

## 2. Problem

- An iPhone cannot see a Linux computer in its AirDrop list.
- People work around this with chat apps, email or cloud storage. These are slow, reduce photo
  quality, and send private files through a third party.
- Existing tools each solve one part. Few cover Apple, Windows, Android and Linux in one app.

## 3. The main technical limit

This section comes first because it shapes the whole plan.

AirDrop does not run over normal Wi-Fi. It runs over AWDL, a direct Wi-Fi link made by Apple. Linux
can only join that link if the Wi-Fi card and its driver allow it.

What we found on the first target computer:

| Check | Result |
|---|---|
| Wi-Fi card | Broadcom BCM43602 (`14e4:43ba`), driver `brcmfmac` |
| AWDL in the card firmware | No. The firmware feature list has no `awdl` entry |
| Monitor mode offered by the driver | No |
| Bluetooth LE advertising | Yes, 5 slots. Useful for waking nearby Apple devices |
| Listed as supported by Owly or Omdrop | No |

**Conclusion:** the built-in Wi-Fi card in this computer cannot do native AirDrop with any project we
found. App to app and browser sharing work on it without extra hardware.

**Way forward:** [Owly](https://github.com/t4t5/owly) is an MIT-licensed Rust project that provides
AWDL and AirDrop on Linux. Its documentation says a USB adapter can run AirDrop as a second card while
the built-in card stays online. USB adapters it lists as working in both directions:

| USB adapter chip | Tested USB ID | Owly status |
|---|---|---|
| MediaTek MT7612U | `0e8d:7612` | Works, exclusive mode |
| Realtek RTL8812BU | `2357:0138` | Works, exclusive mode |
| Realtek RTL8852BU | `35bc:0108` | Works as a second card, must be enabled by hand |
| Atheros AR9271 | `0cf3:9271` | Works, must be enabled by hand |

These results are from Owly's users. We have not tested them. Products with the same name can contain
different chips, so check the USB ID before buying.

## 4. Goals and non-goals

### Goals

- **G1.** Send and receive files, text and links between Linux and iPhone, Mac, Windows and Android.
- **G2.** Give every device a path that works, even with no app installed.
- **G3.** Support native AirDrop on Linux when the hardware allows it.
- **G4.** Keep transfers private: local network only, no account, no tracking.
- **G5.** Ship installable packages for all five platforms from GitHub Actions.

### Non-goals for 1.0

- Transfers over the internet or through a relay server.
- Folder sync or backup.
- Remote control, screen sharing or clipboard sync.
- AirDrop "Contacts Only" mode. It needs an identity signed by Apple, which we cannot issue.
- Native AirDrop from our Windows and Android apps.

## 5. Users

| User | Need |
|---|---|
| Linux user with an iPhone | Move photos and documents both ways, quickly |
| Person in a mixed office | Send a file to a colleague on Windows or macOS |
| Guest | Receive one file without installing anything |
| Developer | Send files from a terminal or a script |

## 6. What works with what

"PC" below means a computer running FerryDrop on Linux.

| Other device | Nothing installed | FerryDrop or LocalSend installed |
|---|---|---|
| iPhone, iPad | Browser page. Native AirDrop with a supported card | Yes |
| Mac | Browser page. Native AirDrop with a supported card | Yes |
| Windows | Browser page. Quick Share is planned after 1.0 | Yes |
| Android | Browser page. Quick Share is planned after 1.0 | Yes |
| Linux | Browser page | Yes |

On iPhone and Mac, the FerryDrop app can also open the system share sheet, which includes the real
AirDrop.

## 7. Functional requirements

Priority: **P0** is required for the first Linux release, **P1** is required for 1.0, **P2** comes
later.

### 7.1 Discovery

| ID | Priority | Requirement |
|---|---|---|
| DIS-1 | P0 | Find LocalSend-compatible devices using multicast `224.0.0.167:53317` |
| DIS-2 | P0 | If multicast finds nothing, scan the local subnet over HTTP |
| DIS-3 | P0 | Let the user add a device by IP address |
| DIS-4 | P0 | Show device name and type, and remove devices that have left |
| DIS-5 | P1 | Let the user hide this device |

**Done when:** a device with LocalSend on the same network appears within 5 seconds.

### 7.2 Sending

| ID | Priority | Requirement |
|---|---|---|
| SND-1 | P0 | Send one or many files in one transfer |
| SND-2 | P0 | Send text and links |
| SND-3 | P0 | Show progress, speed and time left, and allow cancel |
| SND-4 | P0 | Add files by file picker and by drag and drop |
| SND-5 | P1 | Send a folder and keep its structure |
| SND-6 | P1 | Send from the file manager menu (Thunar first) and the mobile share menu |

**Done when:** a 5 GB file arrives with the same SHA-256 hash, and cancel stops the transfer on both
sides within 2 seconds.

### 7.3 Receiving

| ID | Priority | Requirement |
|---|---|---|
| RCV-1 | P0 | Ask before saving. Show sender, file names and total size |
| RCV-2 | P0 | Save to a folder the user chooses. The default is Downloads |
| RCV-3 | P0 | Never overwrite a file. Add a number to the name instead |
| RCV-4 | P0 | Check free disk space before accepting |
| RCV-5 | P0 | Remove partial files after a failed or cancelled transfer |
| RCV-6 | P1 | Accept automatically from devices the user trusts |
| RCV-7 | P1 | Stay in the system tray on desktop and show notifications |

### 7.4 Browser sharing

| ID | Priority | Requirement |
|---|---|---|
| WEB-1 | P0 | Show a QR code that opens a page served by the PC |
| WEB-2 | P0 | Let the browser download files that the PC shares |
| WEB-3 | P0 | Let the browser upload files to the PC |
| WEB-4 | P0 | Protect the page with a random one-time link and an optional PIN |
| WEB-5 | P0 | Close the page when the user stops sharing, or after 10 minutes without use |

**Done when:** an iPhone with no app installed can send a photo to the PC and receive a PDF from it,
using Safari only.

### 7.5 Native AirDrop on Linux

| ID | Priority | Requirement |
|---|---|---|
| AIR-1 | P1 | Detect whether a Wi-Fi card is supported and explain the result in plain words |
| AIR-2 | P1 | Receive files and links from iPhone, iPad and Mac |
| AIR-3 | P1 | Send files and links to iPhone, iPad and Mac |
| AIR-4 | P1 | Use a USB adapter while the built-in Wi-Fi stays connected |
| AIR-5 | P1 | Restore the network state after use, and also after a crash |

The iPhone must be set to **Everyone for 10 Minutes**. The app must tell the user this.

**Done when:** a photo goes both ways between an iPhone and the PC with a supported USB adapter, and
the PC stays online on its built-in Wi-Fi.

### 7.6 Command line

| ID | Priority | Requirement |
|---|---|---|
| CLI-1 | P0 | `ferrydrop list`, `ferrydrop send`, `ferrydrop receive` |
| CLI-2 | P0 | Clear exit codes for success, refusal and failure |
| CLI-3 | P1 | `--json` output for scripts |
| CLI-4 | P1 | `ferrydrop doctor` to check the network, firewall and Wi-Fi card |

### 7.7 Quick Share

| ID | Priority | Requirement |
|---|---|---|
| QS-1 | P2 | Exchange files with the built-in Quick Share on Android and Windows |

## 8. Non-functional requirements

### Security and privacy

- Use HTTPS between apps, with a certificate created on each device. Remember the fingerprint of
  trusted devices, and warn if it changes.
- The browser page uses plain HTTP, because browsers reject self-signed certificates. The app must
  say this, and advise against using it on public Wi-Fi.
- Treat every file name from the network as unsafe. Block absolute paths, `..` and reserved names.
- Limit request size, the number of files and the number of open sessions.
- Never open or run a received file automatically.
- Run as a normal user. Only the AirDrop radio service needs root, and it stays separate.
- No telemetry. Logs must not contain file contents, PINs or tokens.

### Performance targets

- Reach at least 80% of the speed measured by `iperf3` on the same network link.
- Stream files, so memory use does not grow with file size.
- Start the desktop window in under 2 seconds on the first target computer.

### Quality

- Core logic is tested without real network hardware.
- The interface works with a keyboard and a screen reader, and has light and dark themes.
- Text is kept in translation files. English is first and Indonesian is second.

## 9. Technical design

### Technology choices

| Area | Choice | Reason |
|---|---|---|
| Language | Rust | Required. Safe for parsing data from the network |
| App shell | Tauri 2 | One Rust codebase for all five platforms |
| Interface | TypeScript and Svelte | Small and fast. Holds no transfer logic |
| Async runtime | Tokio | Standard choice for Rust networking |
| LocalSend protocol | The Rust core of LocalSend, copied to `vendor/` | Works with the official apps, and is already tested by them |
| Browser page | axum | Small and widely used |
| AirDrop | Owly | MIT-licensed, Rust, active project |
| License | MIT | Simple and compatible with Owly |

The mobile share menus need small parts written in Swift and Kotlin. Rust cannot replace these.

### Project layout

```text
ferrydrop/
├── crates/
│   ├── ferrydrop-core/       # Devices, sessions, storage, trust. No interface code
│   ├── ferrydrop-localsend/  # LocalSend protocol: discovery, client, server
│   ├── ferrydrop-web/        # Browser sharing page
│   ├── ferrydrop-airdrop/    # Linux only. Connects to Owly
│   └── ferrydrop-cli/        # The `ferrydrop` command
├── apps/
│   └── ferrydrop/            # Tauri app for desktop and mobile
├── vendor/
│   └── localsend/            # The Rust core of LocalSend, unchanged
├── docs/
├── site/                     # The website, plain HTML and CSS
└── .github/
```

Every way of sharing reports the same events from `ferrydrop-core`: devices found, files offered,
progress and results. The app and the command line only react to these events. A new protocol can then
be added without changing how they work.

Devices that turn encryption off in LocalSend are not shown, because files would be sent in plain text.

### Platform limits

| Platform | Limit | How we handle it |
|---|---|---|
| iOS | The app cannot keep a server running in the background | Ask the user to keep the app open while receiving |
| iOS | Multicast needs an entitlement approved by Apple | Use subnet scan and QR code until it is approved |
| iOS | Installing on real devices and the App Store needs Apple signing | Build for the simulator until an account is available |
| macOS, Windows | Unsigned apps show a warning | Document it first, sign later |
| Android | Long transfers can be stopped by the system | Use a foreground service with a notification |
| Linux | A firewall can block port 53317 | `ferrydrop doctor` detects it and shows the command to fix it |

### Licensing rule

The open Quick Share projects for Linux (`rquickshare`, `open-quickshare`) use GPL-3.0. Do not copy
their code into this MIT project.

## 10. Build, release and versioning

- Developers run the checks on their own computer. GitHub Actions build the packages and test the other
  systems, but only when somebody starts them.
- Every pull request must pass formatting, linting, tests and a dependency audit.
- Versions follow [Semantic Versioning](https://semver.org). All crates and the app share one version.
- Commits follow [Conventional Commits](https://www.conventionalcommits.org). A release tool reads them
  to choose the next version and update `CHANGELOG.md`.
- The release workflow creates a tag such as `v0.1.0`, builds the packages and publishes them with SHA-256
  checksums.

| Platform | Package |
|---|---|
| Linux | `.deb`, `.AppImage` |
| Windows | `.msi` or `.exe` installer |
| macOS | `.dmg` |
| Android | `.apk` |
| iOS | Simulator build first, then TestFlight |

See [CONTRIBUTING.md](../CONTRIBUTING.md) for the issue, branch and pull request rules.

## 11. Milestones and backlog

Each row becomes one GitHub issue, one branch and one pull request.

### v0.1.0: Linux command line

| # | Issue | Requirements |
|---|---|---|
| 1 | Set up the Cargo workspace and CI checks | Section 10 |
| 2 | Set up automatic versioning and releases | Section 10 |
| 3 | Add device identity, settings and safe file storage | RCV-2 to RCV-5 |
| 4 | Add LocalSend discovery | DIS-1 to DIS-4 |
| 5 | Add LocalSend receiving | RCV-1 |
| 6 | Add LocalSend sending | SND-1 to SND-3 |
| 7 | Add the command line app and `.deb` package | CLI-1, CLI-2 |

### v0.2.0: Linux desktop app

| # | Issue | Requirements |
|---|---|---|
| 8 | Add the Tauri desktop app | SND-3, SND-4, RCV-1 |
| 9 | Add browser sharing with a QR code | WEB-1 to WEB-5 |
| 10 | Add the system tray, notifications and Thunar menu | RCV-7, SND-6 |
| 11 | Add trusted devices and folder sending | RCV-6, SND-5, DIS-5 |

### v0.3.0: Windows, macOS, Android and Indonesian

| # | Issue | Requirements |
|---|---|---|
| 13 | Add `ferrydrop doctor` and Wi-Fi card detection | AIR-1, CLI-3, CLI-4 |
| 16 | Add Windows packages | G5 |
| 17 | Add macOS packages and the system share sheet | G5 |
| 18 | Add the Android app and share menu | G5, SND-6 |
| 19 | Add the iOS app for the simulator | G5 |
| 38 | Add Indonesian and a language setting | Section 8 |
| 39 | Limit what hostile devices in the network can do | Section 8 |

### v0.4.0: Native AirDrop on Linux

| # | Issue | Requirements |
|---|---|---|
| 12 | Test Owly with a USB adapter and write down the results | AIR-4 |
| 14 | Add AirDrop receiving | AIR-2, AIR-5 |
| 15 | Add AirDrop sending | AIR-3, AIR-5 |

### v0.5.0: iPhone app for real devices

| # | Issue | Requirements |
|---|---|---|
| 56 | Offer the iOS app for real devices, with a share menu | G5, SND-6 |

### v1.0.0: Stable

| # | Issue | Requirements |
|---|---|---|
| 20 | Review security, accessibility and translations | Section 8 |

Quick Share (QS-1) is planned after 1.0.

## 12. How we measure success

There is no telemetry, so we measure with a fixed test list before each release.

- At least 95 of 100 test transfers finish without a retry on a normal home network.
- A new user sends a first file within 2 minutes of installing.
- An iPhone user with no app sends a photo to the PC within 1 minute.
- No known high-severity security issue is open at release time.

## 13. Risks

| Risk | Effect | Plan |
|---|---|---|
| Apple changes AirDrop | Native AirDrop stops working | Keep it as a separate transport. The other two paths still work |
| Owly changes or stops | AirDrop work is blocked | Pin the version. The license lets us fork it |
| The USB adapter does not work on this computer | No native AirDrop here | Issue 12 tests this before any AirDrop code is written |
| Apple refuses the multicast entitlement | Slower discovery on iOS | Use subnet scan and QR code |
| A guest network blocks device-to-device traffic | Devices cannot see each other | Detect it and suggest a phone hotspot |

## 14. Open questions

1. Will a supported USB Wi-Fi adapter be bought for native AirDrop? Issues 12, 14 and 15 depend on it.
2. Is an Apple Developer Program membership available? Real iPhone installs and TestFlight depend on
   it.
3. Is "FerryDrop" the final name? At least two small GitHub projects already use it.

## 15. References

- [LocalSend protocol 2.2](https://github.com/localsend/protocol)
- [Owly: AirDrop on Linux, with its supported hardware list](https://github.com/t4t5/owly)
- [Omdrop: radio backends for Apple Broadcom cards](https://github.com/netmojo-systems/omdrop-plugin)
- [OWL: the original open AWDL implementation](https://github.com/seemoo-lab/owl)
- [open-quickshare: Quick Share on Linux](https://github.com/ignotusbucius/open-quickshare)
- [Google: Quick Share support for AirDrop](https://blog.google/security/android-quick-share-support-for-airdrop-security/)
- [Apple: multicast entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.developer.networking.multicast)
- [Tauri: distribution guide](https://v2.tauri.app/distribute/)
