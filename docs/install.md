# Install

Each release on GitHub has these files. Take the one for your system. Version 1.5.1 has only the Windows installer, the source and the checksums.

| System | File | Needs |
| --- | --- | --- |
| macOS | `Retro-Vault-Sync_<version>_universal.dmg` | macOS 13.3 or newer, Apple silicon or Intel |
| Windows | `Retro-Vault-Sync_<version>_x64-setup.exe` | Windows 10 or 11, 64-bit |
| Linux | `Retro-Vault-Sync_<version>_amd64.deb` | Ubuntu 24.04, Debian 13 or newer, 64-bit |
| Linux | `Retro-Vault-Sync_<version>_amd64.AppImage` | A system as new as Ubuntu 24.04, 64-bit |
| All | `retro-vault-sync-<version>-source.tar.gz` | The source the files were built from |
| All | `SHA256SUMS` | The checksum of every file above |

## Your system warns at the first start

The app is not signed yet, because signing needs paid accounts with Apple and a certificate for Windows. Your system can't tell who made it, so it warns once. The installer of 1.5.1 was built on the developer's computer from the tagged source. Later releases are built on GitHub. Either way, [check them against SHA256SUMS](#check-the-files) before you open them.

### macOS

1. Open the disk image and drag Retro Vault Sync to Applications.
2. Open the app. macOS says that it can't check the app for malware. Choose **Done**.
3. Open **System Settings**, then **Privacy & Security**. Below **Security**, choose **Open Anyway** next to Retro Vault Sync, and confirm with your password.

macOS remembers the choice. On macOS 13 and 14 you can instead Control-click the app in Applications, choose **Open**, and then **Open** again.

### Windows

1. Run the installer. Windows says "Windows protected your PC".
2. Choose **More info**, then **Run anyway**.

It installs for your account only and needs no administrator. If Windows lacks WebView2, which shows the app's window, the installer downloads it.

### Linux

The deb installs with `sudo apt install ./Retro-Vault-Sync_<version>_amd64.deb`. A software centre may call the package unverified, because it doesn't come from your system's own sources.

To use the AppImage, make it executable with `chmod +x Retro-Vault-Sync_<version>_amd64.AppImage` and start it. It needs FUSE 2 (`sudo apt install libfuse2t64` on Ubuntu 24.04). Without it, start it with `--appimage-extract-and-run`.

## Check the files

Download `SHA256SUMS` into the folder of the files, then:

- **Linux:** `sha256sum -c --ignore-missing SHA256SUMS` says `OK` for each file you have.
- **macOS:** `shasum -a 256 Retro-Vault-Sync_*.dmg` prints a checksum. It must be the same as the one in `SHA256SUMS`.
- **Windows:** in PowerShell, `Get-FileHash .\Retro-Vault-Sync_*_x64-setup.exe` prints a checksum. It must be the same as the one in `SHA256SUMS`, apart from upper and lower case.

## New versions

The app doesn't update itself and doesn't look for new versions on its own. In **Settings**, **About and logs**, **Check for a new version** asks GitHub once and links to the release. Install a new version over the old one the same way.

## Remove the app

Remove it as any other app: drag it from Applications to the Bin on macOS, use **Settings**, **Apps** on Windows, `sudo apt remove retro-vault-sync` for the deb, or delete the AppImage. Your vaults are folders of their own and stay as they are.
