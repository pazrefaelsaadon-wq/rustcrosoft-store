<p align="center"><img src="docs/img/logo.png" width="96" alt=""></p>

# Rustcrosoft Store

A tiny, fast app store for Windows 10 and 11, written in Rust on top of winget.

- **Download:** see the [latest release](../../releases/latest) (`Rustcrosoft-Store-Setup.exe`, about 3 MB).
- Opens in about half a second and uses around 60 MB of memory. It draws on the CPU, so no GPU driver gets loaded.
- Browse 16,000+ winget apps plus Microsoft Store apps, with search as you type, real app icons, one-click installs and updates, and downloads you can pause, resume or cancel.
- Updates itself: when a new release is out, the button in the title bar lights up.

![Home](docs/img/1-home-dark.png)

## Build

Needs Rust (MSVC toolchain) and, for the installer, [Inno Setup 6](https://jrsoftware.org/isinfo.php).

```powershell
cargo build --release      # target\release\rustcrosoft-store.exe
.\build-setup.ps1          # ..\Rustcrosoft-Store-Setup.exe
```

## Releasing a new version

```powershell
.\release.ps1 0.4.0 "What's new"
```

This sets the version, builds the setup, and publishes a GitHub release with the setup and `latest.json`. Running apps read `latest.json` to offer the update, and they check the setup's SHA-256 before running it.

Rustcrosoft Store is an independent project, not made by or affiliated with Microsoft. App names and icons belong to their owners.
