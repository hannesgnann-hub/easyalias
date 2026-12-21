# EasyAlias

[![Mentioned in Awesome Mac](https://awesome.re/mentioned-badge.svg)](https://github.com/jaywcjlove/awesome-mac#developer-utilities) [![Listed in Open-Source macOS Apps](https://img.shields.io/badge/listed%20in-Open--Source%20macOS%20Apps-0f766e)](https://github.com/serhii-londar/open-source-mac-os-apps#terminal) [![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![GitHub stars](https://img.shields.io/github/stars/hannesgnann-hub/easyalias?style=flat)](https://github.com/hannesgnann-hub/easyalias/stargazers)

**Turn terminal commands into shortcuts and one-click automations.** EasyAlias is a free, open-source desktop app for macOS, Windows and Linux. You manage your aliases and multi-step workflows in a UI instead of hand-editing `.zshrc` files or `.cmd` folders.

[Website](https://easyalias.org) · [Marketplace](https://market.easyalias.org) · [Download](https://github.com/hannesgnann-hub/easyalias/releases/latest) · [Mac App Store](https://apps.apple.com/de/app/easyalias/id6794944241?mt=12) · [Reddit](https://www.reddit.com/r/easyalias/)

![Creating an alias in EasyAlias and using it right away in the terminal](docs/assets/readme/demo.gif)

## What it does

- **Aliases.** Give a command a short name and choose what it does: go to a folder, open a file, run a Gradle or Maven build, or run any custom command. The exact shell line is shown before you save, and every new terminal window has the alias right away. On first start, EasyAlias offers to import the aliases you already have.
- **Automations.** Chain commands and waits that run in one shell session, with live output for each step. You can start from a workflow template, run an automation on a schedule (even while the app is closed), trigger it with a global hotkey, or open its folder in your terminal app (Terminal, Ghostty, iTerm2, Warp, WezTerm, Windows Terminal, …).
- **Marketplace.** Browse ready-made alias and automation packages from [market.easyalias.org](https://market.easyalias.org) right in the app (store button), read every command and import them in one click. Downloaded `.easyaliaspack.json` files also work with the normal Import buttons.
- **Sync (optional).** Keep chosen aliases and automations the same on all your computers through your own [sync server](sync_server/README.md) in Docker, for example on a Raspberry Pi. Commands like `git` or `docker` can go to every device, shell-specific ones only to computers with the same system.
- **Safe to experiment.** Portable JSON backups, a 30-day trash, favorites, groups, search and filters.
- **Accessible.** The macOS app works with VoiceOver and the keyboard alone, and has options for larger text, messages that stay on screen, reduced motion, and confirming deletes.
- **Local.** Everything lives in `~/.easyalias` on your computer. The app needs no account and no cloud.

## Install

| Platform | How |
| --- | --- |
| **macOS** | `brew tap hannesgnann-hub/tap && brew trust hannesgnann-hub/tap && brew install --cask easyalias`<br>or the `.app.zip` from [Releases](https://github.com/hannesgnann-hub/easyalias/releases/latest) |
| **macOS (App Store)** | [Mac App Store](https://apps.apple.com/de/app/easyalias/id6794944241?mt=12): sandboxed edition with alias management only (no automations) |
| **Windows** | `…_x64-setup.exe` from [Releases](https://github.com/hannesgnann-hub/easyalias/releases/latest) |
| **Linux (ARM64)** | `.deb` / `.rpm` from [Releases](https://github.com/hannesgnann-hub/easyalias/releases/latest)<br>or `brew tap hannesgnann-hub/tap && brew trust hannesgnann-hub/tap && brew install easyalias` |
| **Terminal UI** | A standalone TUI for people who prefer the terminal: see [mac_tui](mac_tui/README.md), [linux_tui](linux_tui/README.md), [windows_tui](windows_tui/README.md) |

After installing, open a **new** terminal window to use your aliases.

## Tour

<table>
  <tr>
    <td width="50%"><img src="docs/assets/readme/automations.png" alt="Automation cards with steps, groups, hotkeys and Run buttons"><br><b>Automations</b>: multi-step workflows with live output</td>
    <td width="50%"><img src="docs/assets/readme/templates.png" alt="Workflow templates for Docker, Node, Git, Java and Python"><br><b>Templates</b>: start from a ready-made workflow</td>
  </tr>
  <tr>
    <td><img src="docs/assets/readme/schedule.png" alt="Schedule editor with time, sunrise and sunset triggers and weekdays"><br><b>Schedules</b>: by time, sunrise or sunset, even while the app is closed</td>
    <td><img src="docs/assets/readme/terminal.png" alt="Picker that opens an automation's folder in Ghostty, iTerm2 or Terminal"><br><b>Open in terminal</b>: jump into an automation's folder</td>
  </tr>
  <tr>
    <td><img src="docs/assets/readme/settings-accessibility.png" alt="Settings with appearance, shortcut behavior, start at login and accessibility options"><br><b>Settings</b>: themes, start at login, accessibility</td>
    <td><img src="docs/assets/readme/aliases-dark.png" alt="EasyAlias alias list in dark mode"><br><b>Dark mode</b>: Light, Dark or follow the system</td>
  </tr>
</table>

More screenshots: [sync](docs/assets/readme/sync-aliases.png) · [sync choice](docs/assets/readme/share-choice.png) · [settings](docs/assets/readme/settings-sync.png) · [import review](docs/assets/readme/import-review.png) · [PowerShell](docs/assets/readme/powershell.png) · [suggestions](docs/assets/readme/suggestions.png) · [automation editor](docs/assets/readme/automation-editor.png) · [hotkeys](docs/assets/readme/hotkey.png) · [backup export](docs/assets/readme/export.png) · [import](docs/assets/readme/import.png) · [trash](docs/assets/readme/trash.png) · [tutorial](docs/assets/readme/tutorial.png)

## How it works

EasyAlias stores your aliases as JSON and generates the shell files from them, so your own startup files only ever get a single `source` line.

| | macOS | Linux | Windows |
| --- | --- | --- | --- |
| Generated aliases | `~/.easyalias/aliases.zsh` | `~/.easyalias/aliases.sh` | one `.cmd` file per alias in `~/.easyalias/bin`, plus `~/.easyalias/aliases.ps1` for PowerShell |
| Connected through | `source` line in `.zshrc`, `.bash_profile`, `.bashrc` | `source` line in `.bashrc` or `.zshrc` | user `PATH`; PowerShell profile when connected in Settings |
| Schedules run via | `launchd` | systemd user timers | Task Scheduler |

When EasyAlias imports aliases from your existing shell files, it writes a backup of every file it changes first.

### Marketplace packages

Packages from the marketplace are `*.easyaliaspack.json` files. They contain commands that run in your terminal, so only import packages you trust and read the commands first: the import dialog lists every alias command and every automation step before anything is saved. Import them with **Import** in the alias view (for the aliases) or the automation view (for the automations). For safety, EasyAlias rebuilds every alias command itself instead of trusting the file, never takes a global hotkey from a package, and rejects packages made for another platform. The format is described in [mac_src/README.md](mac_src/README.md#favorites-backups-and-trash).

## Repository

| Folder | What |
| --- | --- |
| [`mac_src`](mac_src/README.md) | macOS app (Tauri) |
| [`mac_src_app_store`](mac_src_app_store/README.md) | sandboxed Mac App Store edition |
| [`windows_src`](windows_src/README.md) | Windows app |
| [`linux_src`](linux_src/README.md) | Linux app |
| [`sync_server`](sync_server/README.md) | optional self-hosted sync server (Node.js, Docker) |
| `mac_tui`, `linux_tui`, `windows_tui` | standalone terminal UIs (Rust + ratatui) |

Each app has its own README with requirements, file locations and architecture notes.

### Build from source

You need [Node.js](https://nodejs.org), [Rust](https://rustup.rs) and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS.

```bash
cd mac_src            # or windows_src / linux_src
npm install
npm run tauri dev     # run in development
npm run tauri build   # build the installer or package
```

Build each app on the OS it targets. For releases, a CI matrix with one job per OS works well ([Tauri guide](https://v2.tauri.app/distribute/pipelines/github/)).

## Support EasyAlias

Hi, I'm Hannes, a Software Engineering student, and I build EasyAlias in my free time. If it saves you time, [sponsoring on GitHub](https://github.com/sponsors/hannesgnann-hub) helps me keep it free and open source. A ⭐ on the repo helps too.

## License

[MIT](LICENSE)
