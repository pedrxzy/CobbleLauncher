# CobbleLauncher 2.0

An independent Minecraft Java Edition launcher built with Rust, Tauri 2, Vue and TypeScript. Not affiliated with Mojang or Microsoft.

## Downloads

See [GitHub Releases](https://github.com/pedrxzy/CobbleLauncher/releases) for available installers. Windows x64 and Linux x64 are the release targets. A Microsoft account with Minecraft Java Edition access is required.

## Features

- Separate Minecraft profiles, Vanilla, Fabric, Forge, NeoForge and Quilt.
- Modrinth and CurseForge content browsing and installation, dependencies and modpacks.
- Resource packs, datapacks, shaders and duplicate detection.
- Microsoft sign-in, skins and capes, and signed launcher updates.
- Portuguese, English and Spanish interfaces.

## Development (Arch Linux / CachyOS)

```sh
sudo pacman -Syu --needed base-devel rustup nodejs npm webkit2gtk-4.1 gtk3 openssl curl wget file libappindicator-gtk3 librsvg
rustup default stable
npm ci
npm run tauri dev
```

Set `COBBLE_MICROSOFT_CLIENT_ID` to the approved public application UUID before building or running the launcher. Never use a client secret for this public client. Minecraft API access may require approval: https://aka.ms/mce-reviewappid.

## Compatibility

The Tauri application identifier and credential storage namespace remain `com.cobblelauncher.alpha` for compatibility with existing Tauri installations. Old Electron 1.x data is not automatically imported. Back up your profiles and worlds before migrating. Linux automatic updates target the AppImage; DEB users should use the appropriate package installation method.

## Release process

The manually triggered GitHub Actions workflow builds signed Windows NSIS and Linux AppImage/DEB packages into a draft release. Configure the public `COBBLE_MICROSOFT_CLIENT_ID` repository variable and the signing key/password repository secrets. Never commit or share signing secrets. Review the draft, test clean installations and signed updates before publishing. Updater signatures are distinct from Windows Authenticode signing.
