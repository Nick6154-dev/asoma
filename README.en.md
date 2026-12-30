# Asoma

Shows the screen of your iPhone or iPad on a Windows PC, with nothing to install on the device. [Leer en español](README.md).

The PC shows a QR code, the device opens it in Safari, and the picture goes straight from one to the other through your network. It is free, open source, and needs no account.

<p align="center">
  <img src="docs/images/pc.png" width="66%" alt="The PC shows a QR code">
  <img src="docs/images/phone-ready.png" width="26%" alt="The iPhone explains which option to choose">
</p>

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

<p align="center">
  <img src="docs/images/pc-live.png" width="66%" alt="The screen of the iPad on the PC">
  <img src="docs/images/phone-sharing.png" width="22%" alt="The iPhone says that it is sharing">
</p>

### "This Connection Is Not Private"

You should not see this warning: the QR code opens `asoma.kante.cc`. It only appears when your own PC serves the page, because there is no Internet or because you chose so. Safari requires HTTPS to share the screen, and nobody certifies local addresses such as `192.168.0.10`, so the PC makes its own certificate. On your home network, tap **Show Details** and then **visit this website**. Do not accept it on a public network.

## Limitations

- **Turning by hand.** Safari does not say when you turn the device, so the picture may be sideways. Press **Rotate** or the R key.
- **No sound.** Safari only shares the picture.
- **No cable connection.** The program detects a device connected by USB, but cannot receive its picture yet.
- **Protected apps.** Some video apps may hide their content while the screen is shared.

## If the picture stops

The device tries to connect again by itself for one minute. If it cannot, the PC shows the most likely reason: weak Wi-Fi, a PC without a network, or a device that stopped answering.

The log keeps the details: lost packets, delay, cuts, and whether iOS paused Safari. Open it from **Not working? > Open log**. It never leaves your PC.

## Privacy

- The video does not go through any server.
- The page `asoma.kante.cc` only carries the data that connects both devices, encrypted with a key inside the QR code. Whoever runs it cannot read that data, but can see the public IP addresses that connect.
- With `page = ""` in the settings, nothing leaves your network.
- There are no accounts, ads or analytics.

## Use your own page

The public page and the small program behind it are in [`relay`](relay). You can publish your own copy on Cloudflare Workers with Node.js 22 and a free account:

```powershell
cd relay
npx wrangler login
npx wrangler deploy
```

The last command shows the address. Write it in `%APPDATA%\Asoma\config.toml` and restart the program:

```toml
[web]
page = "https://asoma.your-account.workers.dev"
```

With `page = ""`, only the page on the PC is used.

## Memory

| Situation | Private memory |
|---|---|
| In the tray | 5 MB |
| Window open | 145-165 MB |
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
| The page `asoma.kante.cc` | Tested with a real iPhone |
| Screen rotation and lost connection warning | Tested with Chrome; real device pending |
| Installer | Built, not tested |
| Windows 11 | Not tested |
| Picture over a USB cable | Pending; the device is only detected |
| MP4 recording | Pending |

## Take part

Clear bug reports, translations and changes are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md). For a security problem, follow [SECURITY.md](SECURITY.md).

## Licence

[GPL-3.0](LICENSE). You can use, study, change and share the program, also commercially. If you distribute a modified version, it must stay free and its code must be available.

The [Albert Sans](https://github.com/usted/Albert-Sans) font is included under its own licence, [SIL Open Font 1.1](crates/mirror-desktop/ui/albert-sans.LICENSE.txt).

## Origin

The idea came from studying [AirPlay-Windows](https://github.com/moieric11/AirPlay-Windows) by moieric11, also GPL-3.0. Asoma does not include its code: it uses standard Safari features instead of the AirPlay protocol.

iPhone, iPad, Safari and AirPlay are trademarks of Apple Inc. Windows is a trademark of Microsoft. This project is not affiliated with either.
