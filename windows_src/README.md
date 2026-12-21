# EasyAlias Windows

EasyAlias Windows is a Tauri desktop app for creating and managing Windows command shortcuts through a desktop UI.

The app uses web technology for the interface, but runs as a local Windows desktop app and can manage files on your machine.

Project website: [easyalias.org](https://easyalias.org)

## ❤️ Support EasyAlias

Hi, I'm Hannes, the creator of EasyAlias and a Software Engineering student.

If EasyAlias saves you time, consider supporting its development.

Your sponsorship helps me fix bugs, develop new features, and keep EasyAlias free and open source.

[Become a GitHub Sponsor](https://github.com/sponsors/hannesgnann-hub)

## Highlights

- create and edit shortcuts through a UI, with 30-day recovery after deletion
- pin favorites above the regular shortcut list
- export all or selected shortcuts to a portable JSON backup and restore selected entries
- detect simple existing `.cmd`/`.bat` aliases in user-owned `PATH` folders on first start and rescan them later from the header import button
- browse paginated Windows suggestions and add them with one click
- choose an action from a dropdown
- preview the generated `cmd.exe` command before saving
- choose files and folders through the native Windows picker
- store `createdAt` and `updatedAt` per shortcut
- keep shortcut data as structured JSON
- automatically generate `.cmd` files for `cmd.exe`
- connect `~\.easyalias\bin` to the user's `PATH` on first Tauri startup
- dismiss status messages manually or let them disappear after three seconds
- build and run multi-step Automations (cmd.exe commands and timed waits) in a chosen working directory, with favorites, groups, a 30-day Trash, and portable JSON backup
- schedule an automation at a fixed time or that day's local sunrise/sunset via Task Scheduler, so it runs even when EasyAlias is closed
- assign a global keyboard shortcut to an automation and trigger it from anywhere while EasyAlias runs
- start from built-in workflow templates (Docker, Node, Git, Java, Python) that open in the editor for review
- open an automation's working directory in an installed terminal app straight from its card
- browse the [EasyAlias Marketplace](https://market.easyalias.org) inside the app: the store button opens a list of packages for this system with search and a type filter; a package shows every alias command and automation step, and **Import** hands it to the regular import dialog (community packages need a confirmation first). Login, likes and uploads stay on the website
- import downloaded marketplace packages through the regular Import buttons
- switch appearance between Light, Dark, and System, toggle suggestions, and start hidden at login from the Settings view
- keep running in the Windows system tray after the window is closed, reachable from a tray menu
- link to the website, marketplace, GitHub repository, EasyAlias subreddit, and sponsor page

The [tour in the main README](../README.md#tour) shows the screens. The screenshots are from the macOS app, but the workflow is the same on Windows.

## Quickstart

```powershell
npm install
npm run dev
```

This starts only the web UI in the browser. In this mode, EasyAlias stores test data in browser `localStorage`.

For the real Windows app:

```powershell
npm run tauri dev
```

In this mode, EasyAlias writes real files under `~\.easyalias\`.

## Requirements

VS Code is enough as an editor. For the Tauri app, you need:

| Tool | Purpose |
| --- | --- |
| Node.js + npm | frontend, dev server, build |
| Rust + Cargo | Tauri backend and desktop app |
| Microsoft C++ Build Tools | Windows Rust/Tauri build toolchain |
| WebView2 Runtime | desktop WebView runtime, usually already installed |

Check your setup:

```powershell
node -v
npm -v
rustc --version
cargo --version
```

If Rust is missing, install it from [rustup.rs](https://rustup.rs/).

If the C++ build tools are missing, install "Desktop development with C++" through the Visual Studio Installer.

## Files on Windows

EasyAlias intentionally manages its own files and does not directly rewrite shell startup files.

```text
~\.easyalias\config.json
~\.easyalias\bin\
~\.easyalias\aliases.ps1
~\.easyalias\.cmd-import-v1
~\.easyalias\import-backup-*\
~\.easyalias\trash.json
~\.easyalias\automations.json
~\.easyalias\automations-trash.json
~\.easyalias\timed-automations.json
~\.easyalias\timed-automation-logs\
~\.easyalias\sun-location.json
~\.easyalias\settings.json
```

Timed automations also create Windows Task Scheduler tasks (`EasyAliasTimedAutomation_<id>` and a shared `EasyAliasSunTimedAutomations`), and "Start at login" registers a run entry for the app itself.

Each alias becomes one command file:

```text
~\.easyalias\bin\beerv2.cmd
~\.easyalias\bin\test1.cmd
```

On first Tauri startup, EasyAlias adds the command folder to your user `PATH` if it is missing:

```text
%USERPROFILE%\.easyalias\bin
```

After the first setup, open a new terminal window. Then commands work in `cmd.exe`:

```cmd
beerv2
test1
```

Verify that Windows can find a generated command:

```cmd
where test1
```

Expected output:

```text
C:\Users\<you>\.easyalias\bin\test1.cmd
```

In PowerShell they work as external commands too. Folder-changing aliases need **Settings → PowerShell** (see [PowerShell](#powershell)).

EasyAlias also creates this helper command if `easya.cmd` does not already conflict with one of your aliases:

```cmd
easya
```

## Import Existing Command Files

On a fresh installation, EasyAlias automatically checks `.cmd` and `.bat` files in `PATH` directories located inside `%USERPROFILE%`. The import icon in the top-right corner repeats this scan at any time. System directories and EasyAlias' own command directory are never scanned.

Only simple alias files with one executable command are offered. Standard `@echo off`, blank lines, and comments are ignored. Multiline batch logic, labels, duplicate names, and location-dependent commands using `%~dp0`, `%~f0`, or `%0` are skipped.

The first-start or manually opened dialog lets you select which files EasyAlias should manage. Before originals are removed, every selected file is copied to:

```text
~\.easyalias\import-backup-<timestamp>\
```

Imported entries become Custom Commands and are regenerated as `.cmd` files under `~\.easyalias\bin`. Choosing **Skip Import** leaves all existing files untouched and closes only the automatic first-start prompt. The manual import icon remains available, and command names already managed by EasyAlias are excluded from later rescans.

## PowerShell

PowerShell starts a `.cmd` file in a separate `cmd.exe`, so an alias like `cd /d ...` cannot move the PowerShell window to another folder. **Settings → PowerShell → Connected** fixes that:

- EasyAlias keeps `~\.easyalias\aliases.ps1` up to date with one PowerShell function per alias. Go to Folder becomes `Set-Location`, Open becomes `Invoke-Item`, Run and the build actions get native PowerShell commands. Custom Commands call their `.cmd` file, so commands written for `cmd.exe` keep working unchanged.
- One line is added to the profile of every installed PowerShell (`Documents\WindowsPowerShell\profile.ps1` and, with PowerShell 7, `Documents\PowerShell\profile.ps1`; a Documents folder in OneDrive is found too):

  ```powershell
  if (Test-Path "$HOME\.easyalias\aliases.ps1") { . "$HOME\.easyalias\aliases.ps1" } # EasyAlias
  ```

- Built-in PowerShell aliases with the same name as one of yours, such as `gp` or `gc`, are removed in that session, so your alias wins like it does in `cmd.exe`.
- **Off** removes the line again and leaves the rest of the profile untouched.

Windows PowerShell does not run profile scripts while its execution policy is `Restricted` (the Windows default). Settings shows this and the command to allow scripts you created yourself:

```powershell
Set-ExecutionPolicy -Scope CurrentUser RemoteSigned
```

## How It Works

For `cmd.exe`, EasyAlias creates normal command files:

```cmd
@echo off
cd /d "%USERPROFILE%\Desktop\projects\beerv2_app"
```

Because `~\.easyalias\bin` is added to the user `PATH`, Windows can resolve `beerv2` as `beerv2.cmd`.

This means:

- aliases work naturally in `cmd.exe`
- new aliases are available in new terminal windows
- PowerShell profiles are only touched when you connect PowerShell in Settings
- each command can be inspected or debugged with `type`

Example:

```cmd
type "%USERPROFILE%\.easyalias\bin\beerv2.cmd"
```

## Troubleshooting

If a command is not found, first open a new `cmd.exe` window. PATH changes only apply to new terminal processes.

Check whether the command folder is in PATH:

```cmd
echo %PATH%
```

Check whether the command file exists:

```cmd
dir "%USERPROFILE%\.easyalias\bin"
```

Check where Windows resolves a command from:

```cmd
where test1
```

If `where test1` finds nothing, start EasyAlias once so it can regenerate `.cmd` files and ensure the PATH entry exists.

If a folder-changing alias does nothing in PowerShell, connect PowerShell in **Settings → PowerShell** and open a new PowerShell window. If aliases still do not exist there, check the execution policy with `Get-ExecutionPolicy`.

**Guide:** On the very first start, after the question about importing existing aliases, EasyAlias opens its short built-in guide once. People updating from an older version, who already have aliases or automations, don't see it. It stays available from the graduation-cap button in the header.

## Development

| Command | Effect |
| --- | --- |
| `npm run dev` | starts the browser preview |
| `npm run build` | builds and checks the web UI |
| `npm run tauri dev` | starts the real Tauri app |
| `npm run tauri build` | builds the Windows installer |

The configured NSIS build writes its installer below:

```text
src-tauri\target\release\bundle\nsis\
```

Copy the finished installer into the repository export folder from PowerShell:

```powershell
Copy-Item .\src-tauri\target\release\bundle\nsis\*.exe ..\windows_export\
```

## Project Structure

```text
windows_src/
  src/
    main.ts            UI logic, data model, command preview
    styles.css         styling

  src-tauri/
    src/main.rs        PATH setup, first-start/manual command import, and persistence
    tauri.conf.json    Tauri app configuration
    icons/              PNG and Windows ICO application icons

  docs/
    ARCHITECTURE.md    technical architecture
```

## Data Model

A shortcut is stored like this:

```json
{
  "id": "uuid",
  "name": "beerv2",
  "path": "~/Desktop/projects/beerv2_app",
  "action": "navigate",
  "commandPreview": "cd /d \"%USERPROFILE%\\Desktop\\projects\\beerv2_app\"",
  "createdAt": "2026-07-08T16:35:00.000Z",
  "updatedAt": "2026-07-08T16:35:00.000Z",
  "favorite": true
}
```

## Shortcut Actions

| Action | Generated command |
| --- | --- |
| Navigate to folder | `cd /d "<path>"` |
| Open | `start "" "<path>"` |
| Execute | `call "<path>" %*` |
| Gradle Build | `cd /d "<path>" && call gradlew.bat build` |
| Maven Build | `cd /d "<path>" && call mvn clean package` |
| Custom Command | user-provided cmd/batch command; uses the selected folder when one is set, otherwise the terminal's current folder |

## Automation Data Model

An automation is stored like this:

```json
{
  "id": "uuid",
  "name": "DevStart",
  "path": "~/Projects/nava",
  "steps": [
    { "id": "uuid", "kind": "command", "command": "npm run dev", "seconds": 0, "behavior": "wait" },
    { "id": "uuid", "kind": "wait", "command": "", "seconds": 10, "behavior": "wait" }
  ],
  "group": "Backend",
  "createdAt": "2026-08-24T18:00:00.000Z",
  "updatedAt": "2026-08-24T18:00:00.000Z"
}
```

Up to 200 automations with up to 100 steps each are supported; commands are limited to 16 KB and captured output is truncated at 20,000 characters.

## Suggested Shortcuts

The optional Suggestions section starts collapsed. Clicking `Use` immediately creates the matching `.cmd` shortcut and removes that name from the available suggestions.

The catalog contains 31 cmd, Git, Gradle Wrapper, Maven Wrapper, Docker, networking, and folder commands, displayed nine per page. Wrapper suggestions use Windows batch syntax such as:

```cmd
call gradlew.bat %*
call mvnw.cmd %*
```

`%*` forwards additional arguments, so `gw clean` runs `gradlew.bat clean`.

## Favorites, Backups, and Trash

Favorites stay above regular shortcuts, with both groups sorted alphabetically. The header export button writes all or selected shortcuts to a versioned EasyAlias JSON backup. Import accepts that backup through the native picker or drag and drop, validates it, and allows a selective restore. Selected matching names replace current managed entries; unselected shortcuts stay unchanged.

**Updates:** EasyAlias looks for a new GitHub release when it starts and twice a day. When there is one, a note at the top offers **Download update**, which opens the right file for this computer (the same downloads as easyalias.org), and **What's new** for the release notes. **×** hides the note until the next version. Settings → Updates shows the installed version, has **Check now**, and switches the automatic check off. Nothing is installed automatically, and the check only asks GitHub for the latest release. The version shown comes from `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`, so raise both before tagging a release.

**Profile:** Settings → Profile → **Export profile…** saves everything in one `EasyAlias-profile-YYYY-MM-DD.json` file (format `easyalias-profile`, version 1): all aliases, automations with their hotkeys, schedules, settings and the sunrise/sunset region. Run history, the Trash and the sync login are left out. **Import profile…** first shows what the file contains and warns when it comes from another operating system. Importing merges: entries with the same id or name are replaced, everything else stays, ids are kept so a connected sync server recognizes the entries, and hotkeys already used on this computer are dropped. Applying the profile's settings is optional; Start at login and Sync always stay as they are on this computer.

The same import buttons also accept marketplace packages (`*.easyaliaspack.json`, format `easyalias-marketplace-package`, version 1). Alias import takes the package's aliases and automation import takes its automations; after importing one part, EasyAlias says whether the file has the other part too. A package whose `platforms` list leaves out `windows` is rejected. Because packages come from other people, EasyAlias rebuilds every alias command from `action` and `path`/`customCommand` instead of trusting the package's `commandPreview` (so the import dialog shows exactly what ends up in the alias's `.cmd` file), never takes a global shortcut from a package, and starts automations without a `path` in the home folder.

Deleted shortcuts move to `~\.easyalias\trash.json` for 30 days. Trash can restore or permanently remove an individual entry, or empty all deleted entries immediately. Restoring also regenerates the matching `.cmd` file.

## Automations

The automations view (top-right play icon) is a separate workspace for repeatable, multi-step workflows, independent from the shortcut list.

An automation has a name, a working directory, and an ordered list of steps. Each step is either:

- **Command** – a command that runs through `cmd.exe` in the automation's working directory. Choose whether the next step waits for the command to finish, or starts as soon as the process begins (useful for long-running dev servers, started with `start /B`).
- **Wait** – a pause of 1 second to 24 hours before the next step runs.

All command steps in one run share a single `cmd.exe` session started in the automation's working directory, so it behaves like one continuous Command Prompt window: a `cd` or a `set` variable in one step is still in effect for every step after it, not just the one it was written in.

Steps run top to bottom. Running an automation opens a progress dialog showing each step's status and captured output; a **Stop** button ends the session immediately, interrupting a command that is still running (a background process started with `start /B` keeps running on its own — Windows has no simple single-line way to report its PID, so background steps always show "Started in background." without one). If any foreground command exits with a non-zero status, the run stops and later steps are marked skipped.

Each automation can optionally carry a **group** label — a free-text tag entered in the editor (with autocomplete suggesting existing group names). The automations list has its own search and filter: search by name, working directory, command text, or group label, and filter to Background (any step that starts a process without waiting), Git, Docker, Build, or any specific group. Choosing **Group view** in the filter dropdown replaces the list with one card per group (plus an "Ungrouped" card when applicable); clicking a card, or clicking the group chip on an automation card, filters straight to that group.

If the working-directory field points at a **file**, the run uses the folder that contains it.

Automations are stored separately from shortcuts in `~\.easyalias\automations.json`, keep their own 30-day Trash in `~\.easyalias\automations-trash.json`, and support the same selective JSON backup export/import as shortcuts. Automations are only available in the real desktop app; the browser preview keeps its automations in `localStorage` and cannot execute commands.

## Timed Automations

The clock icon on an automation card opens a schedule. Pick a trigger kind:

- **Time** — a fixed `HH:MM`.
- **Sunrise** or **Sunset** — that day's real event, recomputed daily for an approximate **region** chosen from a dropdown (stored once in `~\.easyalias\sun-location.json`).

Optionally restrict a schedule to specific weekdays; empty means every day.

EasyAlias registers each schedule with Windows **Task Scheduler** (`schtasks`), so it fires even while the app is closed:

- clock-time entries each get an `EasyAliasTimedAutomation_<id>` task with a daily or weekly (`/SC DAILY` / `/SC WEEKLY /D ...`) trigger at the chosen time, running `EasyAlias.exe --run-timed-automation <id>`
- sunrise/sunset entries share one `EasyAliasSunTimedAutomations` task that runs `EasyAlias.exe --check-sun-timed-automations` every 5 minutes (plus an `EasyAliasSunTimedAutomations_Startup` companion); the checker runs any entry whose computed time for today has passed and that has not already fired today

Each run stamps `lastRunAt` / `lastRunStatus` on its entry so the card can show the last result; per-run output goes to `~\.easyalias\timed-automation-logs\`.

## Keyboard Shortcuts

The keyboard icon on an automation card records a global accelerator (for example `Ctrl+Shift+L`). While EasyAlias runs, pressing it anywhere fires that automation.

- The OS registration is attempted before the shortcut is saved; a combo already claimed by Windows or another app is rejected and nothing is stored.
- Two automations cannot share a combo.
- **Settings → Automation shortcuts** chooses the behavior: **Show run window** or **Run in background** (a failure still surfaces the window).

Shortcuts are stored on the automation (`hotkey` field), travel with backups, and are (re)registered at startup and after any change.

## Settings

The gear icon at the right of the header opens Settings:

| Section | Options | Default |
| --- | --- | --- |
| Appearance | Light / Dark / System | System |
| Automation shortcuts | Show run window / Run in background | Show run window |
| Start at login | On / Off | Off |
| Alias suggestions | On / Off | On |
| PowerShell | Connected / Off | Off |
| Sync | On / Off, plus server address and login | Off |

Values persist in `~\.easyalias\settings.json` and are mirrored to `localStorage` so the theme applies before the backend responds.

## Sync

Optionally, EasyAlias keeps chosen aliases and automations the same on all your Windows PCs through the self-hosted [EasyAlias Sync Server](../sync_server/README.md). The server runs in Docker on your own hardware, for example a Raspberry Pi.

- **Settings → Sync → On**, then enter the server address, port, username and password and click **Connect**. If Sync is off, no sync controls appear anywhere.
- Every alias and automation has a **This PC only** / **All my Windows PCs** / **All devices** choice. **All my Windows PCs** stays with computers of the same system; **All devices** also reaches your other operating systems, which suits commands like `git`, `docker` or `npm`. New entries default to **All my Windows PCs**. Only shared entries are synced.
- Changes from your other PCs arrive right away. EasyAlias also syncs after every change, at startup and every five minutes as a fallback. The newer change wins, and remote deletions land in the Trash. Hotkeys and schedules stay per PC.
- The connection is stored in `~\.easyalias\sync.json`: the server address, username and a device token. The password is not stored.

## System Tray & Startup

EasyAlias adds a Windows system-tray (notification-area) item. Closing the window hides it instead of quitting, so scheduled and shortcut triggers stay available. Reopen from a left click or **Show EasyAlias** in the menu; **Quit EasyAlias** is the real exit.

**Start at login** (Settings) registers a run entry that launches EasyAlias hidden in the tray, using the `--autostarted` flag.

## Documentation Layout

EasyAlias keeps a shared project overview plus platform-specific usage and architecture documents:

| Document | Purpose |
| --- | --- |
| `../README.md` | shared project overview for macOS, Windows, and Linux |
| `../mac_src/README.md` | macOS-specific usage and zsh behavior |
| `../mac_src/docs/ARCHITECTURE.md` | macOS technical architecture |
| `README.md` | Windows-specific usage and cmd/PATH behavior |
| `docs/ARCHITECTURE.md` | Windows technical architecture |
| `../linux_src/README.md` | Linux-specific usage and shell behavior |
| `../linux_src/docs/ARCHITECTURE.md` | Linux technical architecture |

## Roadmap

- search and filter for large shortcut lists
- signed Windows release automation
- optional structured config export and restore

## License

EasyAlias is licensed under the MIT License. See `../LICENSE`.
