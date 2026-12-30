# OpenBudget on your computer

Each [release](https://github.com/openbudgetfun/openbudget/releases) that includes
the desktop app has these files:

| Computer            | File                                                                   |
| ------------------- | ---------------------------------------------------------------------- |
| Mac (Apple silicon) | `openbudget-app-aarch64-apple-darwin-v<version>.tar.gz`                |
| Linux (x86-64)      | `openbudget-app-x86_64-unknown-linux-gnu-v<version>.deb` or `.tar.gz`  |
| Linux (ARM)         | `openbudget-app-aarch64-unknown-linux-gnu-v<version>.deb` or `.tar.gz` |
| Windows (x86-64)    | `openbudget-app-x86_64-pc-windows-msvc-v<version>.exe` or `.zip`       |

The checksums are in a `.sha256` and a `.sha512` file of the same name without
the extension. To check that a file was built by this repository:

```sh
gh attestation verify <file> --repo openbudgetfun/openbudget
```

Every download has the [`openbudget` command](cli.md) inside it.

## Mac

Unpack the file and move the OpenBudget app to Applications. It needs macOS 14.
A release with a `.dmg` of the same name is signed and notarized: open it and drag
OpenBudget to Applications. Without one, the app is not signed by Apple, and
macOS refuses it when a browser downloaded it. Nix and `curl` are not affected.

## Linux

The `.deb` is for Debian 13, Ubuntu 24.04 and newer:

```sh
sudo apt install ./openbudget-app-x86_64-unknown-linux-gnu-v<version>.deb
sudo apt remove openbudget
```

Elsewhere, unpack the `.tar.gz` into one folder. Its `bin`, `lib` and `share`
belong beside each other, and `bin/openbudget-app` starts the app. It needs
GTK 4 and glibc 2.39. A sign-in is kept in the desktop's keyring, such as GNOME
Keyring or KDE Wallet.

## Windows

The `.exe` installs OpenBudget for you alone, in
`%LOCALAPPDATA%\Programs\OpenBudget`, and never asks for an administrator. Remove
it from **Settings → Apps → Installed apps**, which also signs you out on this
computer and removes the app's settings. The `.zip` has the same programs and
needs no installation.

Windows may say it protected your PC, because the files are new or not signed.
To see who signed one, open its **Properties → Digital Signatures**. Once you have
checked the file as above, choose **More info → Run anyway**.
