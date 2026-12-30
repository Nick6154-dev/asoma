# Asoma

Shows the screen of your iPhone or iPad on a Windows PC, with nothing to install on the device. [Leer en español](README.md).

The PC shows a QR code, the device opens it in Safari, and the picture goes straight from one to the other through your network. It is free, open source, and needs no account.

## Requirements

| | You need |
|---|---|
| iPhone | iOS 27 or later, with Safari |
| iPad | iPadOS 27 or later, with Safari |
| PC | 64-bit Windows 10 or 11 |
| Network | Both on the same Wi-Fi or local network |

Earlier versions of Safari cannot share the screen. You can update in **Settings > General > Software Update**.

## How to use it

1. Open Asoma on the PC. If Windows asks about the firewall, allow access.
2. Point the camera of the iPhone or iPad at the code and open the link.
3. Tap **Share screen**.
4. Choose **Share Entire Screen**. Safari only selects its own window; if you leave it that way, your other apps will not be shown.

You can open other apps now. Do not close Safari: the picture would stop.

### "This Connection Is Not Private"

This warning appears when your own PC serves the page. Safari requires HTTPS to share the screen, and nobody certifies local addresses such as `192.168.0.10`, so the PC makes its own certificate. On your home network, tap **Show Details** and then **visit this website**. Do not accept it on a public network.

The warning does not appear with the public page (see below).

## Limitations

- **No sound.** Safari only shares the picture.
- **No cable connection.** The program detects a device connected by USB, but cannot receive its picture yet.
- **Protected apps.** Some video apps may hide their content while the screen is shared.

## Privacy

- The video does not go through any server.
- The public page only carries the data that connects both devices, encrypted with a key inside the QR code. Whoever runs it cannot read that data, but can see the public IP addresses that connect.
- There are no accounts, ads or analytics.

## Public page, without the warning

The [`relay`](relay) folder contains the page and a small program for Cloudflare Workers. To publish your own you need Node.js 22 and a free Cloudflare account:

```powershell
cd relay
npx wrangler login
npx wrangler deploy
```

The last command shows the address. Write it in `%APPDATA%\Asoma\config.toml` and restart the program:

```toml
[web]
page = "https://share-screen.your-account.workers.dev"
```

If the page is unavailable, the program uses the one on the PC.

## Memory

| Situation | Private memory |
|---|---|
| In the tray | 5 MB |
| Window open | 140-150 MB |
| Showing the screen | 215-260 MB |

Almost all of it belongs to WebView2, the Windows component that draws the window. It is freed when you close it.

## Build

You need stable Rust and the Visual Studio C++ tools.

```powershell
cargo build --release --locked -p mirror-desktop
```

The program is written to `target/release/asoma.exe`. The design is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), in Spanish.

## Status

| Feature | Status |
|---|---|
| Sharing from an iPhone and an iPad over Wi-Fi | Tested with real devices |
| Public Cloudflare page | Tested with Chrome; Safari pending |
| Screen rotation and lost connection warning | Tested with Chrome; real device pending |
| Installer | Built, not tested |
| Windows 11 | Not tested |
| Picture over a USB cable | Pending; the device is only detected |
| MP4 recording | Pending |

## Take part

Clear bug reports, translations and changes are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md). For a security problem, follow [SECURITY.md](SECURITY.md).

## Licence

[GPL-3.0](LICENSE). You can use, study, change and share the program, also commercially. If you distribute a modified version, it must stay free and its code must be available.

## Origin

The idea came from studying [AirPlay-Windows](https://github.com/moieric11/AirPlay-Windows) by moieric11, also GPL-3.0. Asoma does not include its code: it uses standard Safari features instead of the AirPlay protocol.

iPhone, iPad, Safari and AirPlay are trademarks of Apple Inc. Windows is a trademark of Microsoft. This project is not affiliated with either.
