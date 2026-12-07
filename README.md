<p align="center"><img src="src-tauri/icons/128x128@2x.png" width="96" alt=""></p>

<h1 align="center">HoploDex</h1>

<p align="center"><b>A private inventory of your firearm collection.</b></p>

<p align="center">
<a href="https://github.com/exodious/HoploDex/releases/latest"><b>Download</b></a> ·
<a href="https://exodious.github.io/HoploDex/"><b>See what it does</b></a> ·
Linux, macOS and Windows · Free and open source
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/showcase/tiles-dark.png">
  <img src="docs/showcase/tiles-light.png" alt="The collection as photo tiles: handguns, rifles and a shotgun, each with its value and insurance coverage.">
</picture>

Record every firearm and accessory with its photos, papers and value, and see
what your insurance covers. It all stays on your computer, encrypted with your
passphrase.

- **Your whole collection:** search, sort, filter and group it, see what it's
  worth and where it's kept, audit it, and watch its photos as a slideshow.
- **Insurance:** spot anything uninsured, under-insured or about to expire, and
  keep each policy's documents with it.
- **Paperwork:** photos and documents (PDF, TIFF, Word, Excel and more) with
  each record: bills of sale, receipts, manuals.
- **Accessories:** optics, lights, suppressors, etc., and what they're mounted on.
- **Peace of mind:** AES-256 encrypted, offline, backed up, and locked when you
  step away.

## Supported platforms

This is the one place that says which systems HoploDex supports; the release
notes and [RELEASING.md](RELEASING.md) point here. "Supported" carries no
obligation: HoploDex is free software, offered without warranty (below).

| System | Releases | Package |
|---|---|---|
| Linux, x86-64 | Any distribution with Flatpak | The Flatpak (`.flatpak`), which brings its own GNOME runtime from Flathub |
| | Ubuntu LTS from 24.04 (24.04 and 26.04); no other Ubuntu release | The `.deb` |
| | Fedora 44 and later | The `.rpm` |
| macOS, Apple silicon | macOS 26 and later; no Intel Macs | The `.dmg` |
| Windows, x86-64 | Windows 11 and Windows Server 2025, with the WebView2 runtime; not in S mode | The setup `.exe` |

Older Linux systems, Ubuntu 22.04 among them, can use the Flatpak. A Windows
computer in S mode runs only apps from the Microsoft Store, which HoploDex
isn't in: it has to leave S mode first. Each release's notes say how to
install it, and how to open a build that isn't signed by a paid certificate.
For the Flatpak that is `flatpak install --user` with the file, which also
fetches the runtime: a software center installing it for just your user can
report a missing runtime when your user has no Flatpak runtimes yet.
By default the Flatpak can reach only the `HoploDex` folder in your Documents
folder and removable drives, so its choosers show only those. To give it another
folder, run this with that folder in place of `<folder>`, then restart HoploDex:
`flatpak override --user --filesystem=<folder> io.github.exodious.HoploDex`.

## The troubleshooting log

While HoploDex is before version 1.0, it keeps a troubleshooting log on this
computer, up to 4 MiB and for up to 14 days. It is designed to leave out your
records, file names, passphrases and how many items you have. Nothing is sent
anywhere, and you can read it before you share it. You can turn it off in About.
From version 1.0 it is off unless you turn it on. A file over 14 days old is
deleted the next time HoploDex starts.

To gather a log for a problem you can repeat:

1. Open **About HoploDex**, and turn the log on if it is off.
2. Choose **Detailed until you quit**, and repeat the problem.
3. Choose **Show log file**, read it, and attach it to your report.

If the problem happens before you can reach About, start HoploDex with extra
detail for that one run:

| Where | The one line |
|---|---|
| Linux | `HOPLODEX_LOG=debug hoplodex` |
| Flatpak | `flatpak run --env=HOPLODEX_LOG=debug io.github.exodious.HoploDex` |
| macOS | `open --env HOPLODEX_LOG=debug -a HoploDex` |
| Windows (PowerShell) | `$env:HOPLODEX_LOG='debug'; & "<the folder HoploDex is installed in>\hoplodex.exe"` |

Attach or copy the log file, whose folder is below, before you start HoploDex again
without the variable. Unless the log is turned on in About, that start can delete it.

The file is `hoplodex.log` in the `logs` folder of HoploDex's cache:

| Where | The folder |
|---|---|
| Linux | `~/.cache/io.github.exodious.HoploDex/logs` |
| Flatpak | `~/.var/app/io.github.exodious.HoploDex/cache/io.github.exodious.HoploDex/logs` |
| macOS | `~/Library/Caches/io.github.exodious.HoploDex/logs` |
| Windows | `%LOCALAPPDATA%\io.github.exodious.HoploDex\logs` |

`HOPLODEX_LOG=off` writes nothing for that run, and `HOPLODEX_LOG=on` writes at the
usual level.

## Development

See [DEVELOPMENT.md](DEVELOPMENT.md) for the development container,
prerequisites, and how to build, test, lint, take screenshots and run the
app against a seeded human-testing collection.

## Found a bug?

Please [open an issue](https://github.com/exodious/HoploDex/issues/new). Bug
reports are very welcome, though HoploDex isn't accepting code contributions.
Report security problems privately instead, as [SECURITY.md](SECURITY.md) says.

## License

Copyright (C) 2026 exodious and the HoploDex contributors

HoploDex is free software: you can redistribute it and/or modify it under the
terms of the GNU General Public License as published by the Free Software
Foundation, version 3 only. It is distributed in the hope that it will be
useful, but WITHOUT ANY WARRANTY, to the extent permitted by law; without even
the implied warranty of MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.
See the GNU General Public License in [LICENSE](LICENSE) for more details.

Additional permission under GNU GPL version 3 section 7

If you modify this Program, or any covered work, by linking or combining it
with Microsoft's WebView2 loader (WebView2Loader or WebView2LoaderStatic,
from the Microsoft WebView2 SDK), or a modified version of that library,
containing parts covered by the terms of the Microsoft WebView2 SDK's
license, the licensors of this Program grant you additional permission to
convey the resulting work.

The copy of this permission that the build's notices read is
[licenses/additional-permission.txt](licenses/additional-permission.txt).

The notices for the third-party components in each build are in that build's
`NOTICES.txt` and in About HoploDex.
