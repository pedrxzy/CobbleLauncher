
# CobbleLauncher 2.0

An independent, modern Minecraft Java Edition launcher built with Rust, Tauri 2, Vue and TypeScript.

## Downloads

Download CobbleLauncher 2.0.0 from the official [GitHub Releases](https://github.com/pedrxzy/CobbleLauncher/releases/latest).

| Platform | Architecture | Installer |
|---|---|---|
| Windows | x64 | EXE (NSIS) |
| Linux | x64 | AppImage |
| Linux | x64 | DEB |

A Microsoft account with Minecraft Java Edition access is required.

## Features

- Independent Minecraft installations and profiles.
- Vanilla, Fabric, Forge, NeoForge and Quilt support.
- Integrated Modrinth and CurseForge browsers.
- Automatic dependency installation.
- Modpack installation.
- Resource pack, datapack and shader management.
- Cross-platform duplicate content detection.
- Enable, disable and remove installed content.
- Microsoft account authentication.
- Skin and cape management.
- Configurable RAM allocation.
- Automatic signed launcher updates.
- Portuguese, English and Spanish support.

## Technologies

- Rust
- Tauri 2
- Vue 3
- TypeScript
- Vite
- Lighty Launcher

## Automatic Updates

CobbleLauncher includes an integrated update system powered by GitHub Releases.

Updates are cryptographically signed and verified before installation.

Automatic updates are supported on Windows and Linux AppImage installations. DEB users should update using the appropriate package installation method.

## Development (Arch Linux / CachyOS)

```sh
sudo pacman -Syu --needed base-devel rustup nodejs npm webkit2gtk-4.1 gtk3 openssl curl wget file libappindicator-gtk3 librsvg

rustup default stable

npm ci

npm run tauri dev
```

Set `COBBLE_MICROSOFT_CLIENT_ID` to an approved public Microsoft application UUID before building or running the launcher.

Never use a client secret for this public client.

Minecraft API access may require approval:
https://aka.ms/mce-reviewappid

## Building

```sh
npm run build
npm run tauri build
```

Signed release builds require the appropriate Tauri signing credentials.

## Compatibility

CobbleLauncher 2.0 introduces a new Rust and Tauri architecture, replacing the previous Electron-based launcher.

The internal application identifier and credential storage namespace remain `com.cobblelauncher.alpha` for compatibility with existing Tauri installations.

Data from Electron-based 1.x versions is not automatically imported. Back up your profiles and worlds before migrating.

## Release Process

Official releases are built using GitHub Actions.

The release workflow generates:

- Windows NSIS installers.
- Linux AppImage packages.
- Linux DEB packages.
- Cryptographic update signatures.
- Update manifest (`latest.json`).

Signing credentials are securely configured through GitHub Actions secrets. Never commit or share private signing keys.

Installers and automatic updates should be tested before a release is designated stable.

Updater signatures are distinct from Windows Authenticode signing.

## Feedback and Bug Reports

Found a bug or have a suggestion?

[Open an issue](https://github.com/pedrxzy/CobbleLauncher/issues).

## Disclaimer

CobbleLauncher is an independent project and is not affiliated with, endorsed by, or associated with Mojang Studios or Microsoft.

Minecraft is a trademark of Microsoft and Mojang Studios.
