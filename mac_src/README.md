# EasyAlias macOS

EasyAlias macOS is a Tauri desktop app for creating and managing zsh aliases through a desktop UI.

The app uses web technology for the interface, but runs as a local macOS desktop app and can manage files on your machine.

Project website: [easyalias.org](https://easyalias.org) | [Mac App Store](https://apps.apple.com/de/app/easyalias/id6794944241?mt=12) | Listed in [Awesome Mac](https://github.com/jaywcjlove/awesome-mac#developer-utilities) and [Open-Source macOS Apps](https://github.com/serhii-londar/open-source-mac-os-apps#terminal)

## ❤️ Support EasyAlias

Hi, I'm Hannes, the creator of EasyAlias and a Software Engineering student.

If EasyAlias saves you time, consider supporting its development.

Your sponsorship helps me fix bugs, develop new features, and keep EasyAlias free and open source.

[Become a GitHub Sponsor](https://github.com/sponsors/hannesgnann-hub)

## Highlights

- create and edit aliases through a UI, with 30-day recovery after deletion
- pin favorites above the regular alias list
- search aliases by name or command and filter by favorites, Git, Docker, navigation, or build
- selectively export aliases to a portable JSON backup and restore selected entries through file selection or drag and drop
- detect existing simple aliases in `~/.zshrc`, `~/.bash_profile` and `~/.bashrc` on first start and rescan them later from the header import button
- browse paginated macOS alias suggestions and add them with one click
- choose an action from a dropdown
- preview the generated shell command before saving
- choose files and folders through the native macOS picker
- store `createdAt` and `updatedAt` per alias
- keep alias data as structured JSON
- automatically generate an `aliases.zsh` file for your terminal
- connect itself to `~/.zshrc`, `~/.bash_profile` and `~/.bashrc` on first Tauri startup
- dismiss status messages manually or let them close automatically after three seconds
- build and run multi-step Automations (shell commands and timed waits) in a chosen working directory, with favorites, groups, a 30-day Trash, and portable JSON backup
- schedule an automation at a fixed time or that day's local sunrise/sunset via `launchd`, so it runs even when EasyAlias is closed
- assign a global keyboard shortcut to an automation and trigger it from anywhere while EasyAlias runs
- start from built-in workflow templates (Docker, Node, Git, Java, Python) that open in the editor for review
- open an automation's working directory in an installed terminal app straight from its card
- browse the [EasyAlias Marketplace](https://market.easyalias.org) inside the app: the store button opens a list of packages for this system with search and a type filter; a package shows every alias command and automation step, and **Import** hands it to the regular import dialog (community packages need a confirmation first). Login, likes and uploads stay on the website
- import downloaded marketplace packages through the regular Import buttons
- switch appearance between Light, Dark, and System, toggle alias suggestions, and start hidden at login from the Settings view
- keep running in the macOS menu bar after the window is closed, reachable from a tray menu
- work with VoiceOver and the keyboard alone (focus handling, Escape closes dialogs and popovers, announced status messages), plus Accessibility settings for messages that stay on screen, larger text and controls, reduced motion, and a confirmation before deleting
- link to the website, marketplace, GitHub repository, EasyAlias subreddit, and sponsor page

![EasyAlias macOS alias manager](../docs/assets/readme/aliases.png)

## Install

Install the sandboxed edition from the [Mac App Store](https://apps.apple.com/de/app/easyalias/id6794944241?mt=12), or install this direct desktop edition as a Homebrew cask:

```zsh
brew tap hannesgnann-hub/tap
brew trust hannesgnann-hub/tap
brew install --cask easyalias
```

## Quickstart

```zsh
npm install
npm run dev
```

This starts only the web UI in the browser. In this mode, EasyAlias stores test data in browser `localStorage`.

For the real macOS app:

```zsh
npm run tauri dev
```

In this mode, EasyAlias writes real files under `~/.easyalias/`.

**Guide:** On the very first start, after the question about importing existing aliases, EasyAlias opens its short built-in guide once. People updating from an older version, who already have aliases or automations, don't see it. It stays available from the graduation-cap button in the header.

## Requirements

VS Code is enough as an editor. For the Tauri app, you need:

| Tool | Purpose |
| --- | --- |
| Node.js + npm | frontend, dev server, build |
| Xcode Command Line Tools or Xcode | macOS build toolchain |
| Rust + Cargo | Tauri backend and desktop app |

Check your setup:

```zsh
node -v
npm -v
xcode-select -p
rustc --version
cargo --version
```

If Rust is missing:

```zsh
curl --proto '=https' --tlsv1.2 https://sh.rustup.rs -sSf | sh
```

Then open a new terminal.

## Files on Your Mac

EasyAlias intentionally manages its own files and does not directly rewrite your whole `~/.zshrc`.

```text
~/.easyalias/config.json
~/.easyalias/aliases.zsh
~/.easyalias/.zshrc-import-v1
~/.easyalias/trash.json
~/.easyalias/automations.json
~/.easyalias/automations-trash.json
~/.easyalias/timed-automations.json
~/.easyalias/timed-automation-logs/
~/.easyalias/sun-location.json
~/.easyalias/settings.json
```

Timed automations additionally register `launchd` jobs under `~/Library/LaunchAgents/dev.hannesgnann.easyalias.*`, and "Start at login" registers a launch agent for the app itself.

On first Tauri startup, EasyAlias appends this line to `~/.zshrc` if it is missing:

```zsh
source ~/.easyalias/aliases.zsh
```

It also creates this shortcut if `easya` does not already exist:

```zsh
alias easya='open /Applications/EasyAlias.app'
```

**Alias file location:** Settings → **Alias file** moves the generated file out of `~/.easyalias`, for example to `~/.config/zsh/aliases/easyalias.zsh` in a dotfiles repository. EasyAlias writes the file at the new place, points its source line in `~/.zshrc`, `~/.bash_profile` and `~/.bashrc` there and removes the old generated file. If your dotfiles already load that file (a simple `source` / `.` line, followed like the alias import does), EasyAlias removes its own source line instead of adding a second one. It only takes a file it created or an empty one, never a startup file or a file you wrote, and rewrites it on every change. The choice is stored as `aliasFile` in `~/.easyalias/settings.json`, so the TUI writes to the same file. **Use default** moves it back.

After installing the app to `/Applications`, you can open it from the terminal:

```zsh
easya
```

New or changed aliases are available automatically in new terminal windows. In an already open terminal, reload them with:

```zsh
source ~/.zshrc
```

## Import Existing Aliases

On a fresh installation, EasyAlias automatically scans `~/.zshrc` for conservative one-line declarations such as:

```zsh
alias ll='ls -lah'
alias project="cd \"$HOME/Desktop/My Project\""
```

The file is parsed as text and is never executed during detection. EasyAlias also follows simple local `source path` and `. path` declarations below your home folder, including `$HOME`, `${HOME}`, `~/...`, and relative paths. Dynamic shell expressions, globs, files outside your home folder, and EasyAlias' generated alias file are ignored. When matches are found, the first-start dialog lets you select which aliases EasyAlias should manage. The import icon in the top-right corner runs the same safe scan again at any time, including after the first-start prompt was skipped. Selected aliases are imported as Custom Commands so their command text remains intact.

Before changing selected lines, EasyAlias creates a timestamped backup:

```text
~/.zshrc.easyalias-backup-<timestamp>
```

Imported source lines are replaced with harmless `:` markers, while unselected aliases and all other shell configuration remain unchanged. Choosing **Skip Import** leaves every existing alias untouched and records that the automatic first-start prompt was handled. It does not disable the manual import button. Aliases already managed by EasyAlias are excluded from later rescans.

For safety, the automatic scanner skips:

- indented aliases that may belong to conditions or functions
- zsh alias options such as `alias -g`
- multiple aliases declared on one line
- alias names declared more than once
- malformed or multiline declarations
- the `easya` application shortcut

## Suggested Aliases

The optional Suggestions section starts collapsed. Clicking `Use` immediately saves the selected suggestion as a real alias; no second click on `Add` is required. Suggestions whose names are already managed disappear from the available list.

The 31-entry catalog includes common shell, Git, Gradle Wrapper, Maven Wrapper, Docker, networking, and folder shortcuts. Nine suggestions appear per page. Examples include `ll`, `gs`, `gaa`, `gcm`, `gw`, `mw`, `dcu`, `dcd`, `dcub`, `ports`, and `downloads`.

![Paged Git and Docker alias suggestions](../docs/assets/readme/suggestions.png)

## Favorites, Backups, and Trash

The star button toggles an alias as a favorite. Favorites are sorted before regular aliases, while each group remains alphabetical.

The export button opens a review dialog where all aliases are selected by default. Choose any subset and save it as a versioned `EasyAlias-backup-YYYY-MM-DD.json` file. The neighboring import button accepts an EasyAlias backup through the native picker or drag and drop, validates it, and lets you select which entries to restore. A selected alias with an existing name replaces that managed entry; unselected aliases do not change.

**Updates:** EasyAlias looks for a new GitHub release when it starts and twice a day. When there is one, a note at the top offers **Download update**, which opens the right file for this computer (the same downloads as easyalias.org), and **What's new** for the release notes. **×** hides the note until the next version. Settings → Updates shows the installed version, has **Check now**, and switches the automatic check off. Nothing is installed automatically, and the check only asks GitHub for the latest release. The version shown comes from `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json`, so raise both before tagging a release.

**Profile:** Settings → Profile → **Export profile…** saves everything in one `EasyAlias-profile-YYYY-MM-DD.json` file (format `easyalias-profile`, version 1): all aliases, automations with their hotkeys, schedules, settings and the sunrise/sunset region. Run history, the Trash and the sync login are left out. **Import profile…** first shows what the file contains and warns when it comes from another operating system. Importing merges: entries with the same id or name are replaced, everything else stays, ids are kept so a connected sync server recognizes the entries, and hotkeys already used on this computer are dropped. Applying the profile's settings is optional; Start at login and Sync always stay as they are on this computer.

![Choosing aliases for a portable JSON backup](../docs/assets/readme/export.png)

![Selecting or dropping an EasyAlias backup for restore](../docs/assets/readme/import.png)

The same import buttons also accept marketplace packages (`*.easyaliaspack.json`, format `easyalias-marketplace-package`, version 1). Alias import takes the package's aliases and automation import takes its automations; after importing one part, EasyAlias says whether the file has the other part too. A package whose `platforms` list leaves out `macos` is rejected. Because packages come from other people, EasyAlias rebuilds every alias command from `action` and `path`/`customCommand` instead of trusting the package's `commandPreview`, never takes a global shortcut from a package, and starts automations without a `path` in the home folder.

Deleting an alias moves it to `~/.easyalias/trash.json`. Trash entries are retained for 30 days and are purged when Trash is loaded after their retention period. The Trash dialog can restore one alias, permanently delete one alias, or empty all deleted entries.

![Recovering or permanently deleting a macOS alias](../docs/assets/readme/trash.png)

## Search and Filter

The search field matches an alias's name or generated command. The filter dropdown next to it narrows the list to Favorites, Git, Docker, Navigation (Go to Folder actions), or Build (Gradle/Maven actions plus common build commands such as `make`, `cargo build`, or `npm run build`). Search and filter combine, and the alias count shows how many entries match out of the total.

## Automations

The automations view (top-right play icon) is a separate workspace for repeatable, multi-step workflows, independent from the alias list.

An automation has a name, a working directory, and an ordered list of steps. Each step is either:

- **Command** – a shell command. Choose whether the next step waits for the command to finish, or starts as soon as the process begins (useful for long-running dev servers).
- **Wait** – a pause of 1 second to 24 hours before the next step runs.

All command steps in one run share a single shell session started in the automation's working directory, so it behaves like one continuous terminal: a `cd` or an exported variable in one step is still in effect for every step after it, not just the one it was written in.

Steps run top to bottom. Running an automation opens a progress dialog showing each step's status and captured output; a **Stop** button ends the session immediately, interrupting a command that is still running (a background process that already launched keeps running on its own). If any foreground command exits with a non-zero status, the run stops and later steps are marked skipped.

Each automation can optionally carry a **group** label — a free-text tag entered in the editor (with autocomplete suggesting existing group names). The automations list has its own search and filter, matching aliases: search by name, working directory, command text, or group label, and filter to Favorites, Background (any step that starts a process without waiting), Git, Docker, Build, or any specific group. Choosing **Group view** in the filter dropdown replaces the list with one card per group (plus an "Ungrouped" card when applicable); clicking a card, or clicking the group chip on an automation card, filters straight to that group.

The working-directory field also accepts a **file** path — for an automation that only edits one file, the run uses the folder that contains it.

Automations are stored separately from aliases in `~/.easyalias/automations.json`, keep their own 30-day Trash in `~/.easyalias/automations-trash.json`, and support the same selective JSON backup export/import as aliases. Automations are only available in the real desktop app; the browser preview keeps its automations in `localStorage` and cannot execute commands.

## Timed Automations

The clock icon on an automation card opens a schedule modal. Pick a trigger kind:

- **Time** — a fixed `HH:MM`.
- **Sunrise** or **Sunset** — that day's real event, recomputed daily from a NOAA-style calculation for an approximate **region** chosen from a dropdown (US, EU, UK, Asia, Australia buckets). A single shared region is stored in `~/.easyalias/sun-location.json`.

Optionally restrict a schedule to specific weekdays; an empty selection means every day. Toggling the schedule off keeps the entry but unregisters it.

EasyAlias registers each schedule with `launchd`, so it fires even while the app is closed:

- clock-time entries each get their own exact-fire `StartCalendarInterval` agent
- sunrise/sunset entries share one periodic checker agent (`--check-sun-timed-automations`, every 5 minutes) that runs any entry whose computed time for today has passed and that has not already fired today

`launchd` runs a hidden copy of the app binary with `--run-timed-automation <id>` (or `--check-sun-timed-automations`); each run records its outcome so the card and modal can show "Last run … succeeded/failed". Per-run stdout/stderr goes to `~/.easyalias/timed-automation-logs/`.

`launchd` only runs agents while you are logged in and the Mac is awake; a job missed while the Mac was asleep runs shortly after it wakes.

## Keyboard Shortcuts

The keyboard icon on an automation card records a global accelerator (for example `Cmd+Shift+L`). While EasyAlias is running, pressing it anywhere fires that automation.

- The OS registration is attempted before the shortcut is saved; a combo already claimed by the system or another app is rejected and nothing is stored.
- Two automations cannot share a combo.
- **Settings → Automation shortcuts** chooses the behavior: **Show run window** (brings EasyAlias forward and shows live output) or **Run in background** (runs headlessly; a failure still surfaces the window).

Shortcuts are stored on the automation itself (`hotkey` field) and travel with backups. They are registered at startup and re-synced after any change.

## Settings

The gear icon at the right of the header opens the Settings view:

| Section | Options | Default |
| --- | --- | --- |
| Appearance | Light / Dark / System | System |
| Automation shortcuts | Show run window / Run in background | Show run window |
| Start at login | On / Off | Off |
| Alias suggestions | On / Off | On |
| Sync | On / Off, plus server address and login | Off |
| Accessibility | Keep messages, larger UI, reduce motion, confirm deletes | all Off |

Values persist in `~/.easyalias/settings.json` and are mirrored to `localStorage` so the theme applies before the backend responds. "System" follows the macOS light/dark setting live.

## Sync

Optionally, EasyAlias keeps chosen aliases and automations the same on all your Macs through the self-hosted [EasyAlias Sync Server](../sync_server/README.md). The server runs in Docker on your own hardware, for example a Raspberry Pi.

- **Settings → Sync → On**, then enter the server address, port, username and password and click **Connect**. If Sync is off, no sync controls appear anywhere.
- Every alias and automation has a **This Mac only** / **All my Macs** / **All devices** choice. **All my Macs** stays with computers of the same system; **All devices** also reaches your other operating systems, which suits commands like `git`, `docker` or `npm`. New entries default to **All my Macs**. Only shared entries are synced.
- Changes from your other Macs arrive right away. EasyAlias also syncs after every change, at startup and every five minutes as a fallback. The newer change wins, and remote deletions land in the Trash. Hotkeys and schedules stay per Mac.
- The connection is stored in `~/.easyalias/sync.json` (mode 600): the server address, username and a device token. The password is not stored.

## Menu Bar & Startup

EasyAlias installs a menu-bar item (a monochrome template icon that follows the menu-bar color). Closing the window hides it instead of quitting, so scheduled and shortcut triggers keep working. Reopen the window with a left click on the icon or **Show EasyAlias** from the right-click menu; **Quit EasyAlias** (or `Cmd+Q`) is the real exit.

The app menu has the usual macOS entries: **EasyAlias → Settings…** (`Cmd+,`) opens the Settings view from anywhere in the app, next to About, Hide and Quit, plus the Edit menu for copy and paste.

**Start at login** (Settings) registers a launch agent that starts EasyAlias hidden in the menu bar when you sign in, using the `--autostarted` flag.

## Development

| Command | Effect |
| --- | --- |
| `npm run dev` | starts the browser preview |
| `npm run build` | builds and checks the web UI |
| `npm run tauri dev` | starts the real Tauri app |
| `npm run tauri build` | builds the macOS app bundle |

The configured build produces:

```text
src-tauri/target/release/bundle/macos/EasyAlias.app
```

Install the local build and create the repository export archive with:

```zsh
cp -R src-tauri/target/release/bundle/macos/EasyAlias.app /Applications/
ditto -c -k --keepParent src-tauri/target/release/bundle/macos/EasyAlias.app ../mac_export/EasyAlias.zip
```

## Project Structure

```text
mac_src/
  src/
    main.ts            UI logic, data model, command preview
    styles.css         styling

  src-tauri/
    src/main.rs        Tauri commands, launchd scheduling, global shortcuts, tray, autostart
    tauri.conf.json    Tauri app configuration
    icons/              app icons plus tray-icon.png (menu-bar template)

  docs/
    ARCHITECTURE.md    technical architecture
```

## Data Model

An alias is stored like this:

```json
{
  "id": "uuid",
  "name": "beerv2",
  "path": "~/Desktop/projects/beerv2_app",
  "action": "navigate",
  "commandPreview": "cd \"$HOME/Desktop/projects/beerv2_app\"",
  "createdAt": "2026-07-08T16:35:00.000Z",
  "updatedAt": "2026-07-08T16:35:00.000Z",
  "favorite": true
}
```

## Alias Actions

| Action | Generated command |
| --- | --- |
| Navigate to folder | `cd "<path>"` |
| Open | `open "<path>"` |
| Execute | `"<path>"` |
| Gradle Build | `cd "<path>" && ./gradlew build` |
| Maven Build | `cd "<path>" && mvn clean package` |
| Custom Command | user-provided shell command; uses the selected folder when one is set, otherwise the terminal's current folder |

## Automation Data Model

An automation is stored like this:

```json
{
  "id": "uuid",
  "name": "DevStart",
  "path": "~/Projects/nava",
  "steps": [
    { "id": "uuid", "kind": "command", "command": "docker compose up -d", "seconds": 0, "behavior": "wait" },
    { "id": "uuid", "kind": "wait", "command": "", "seconds": 10, "behavior": "wait" }
  ],
  "favorite": false,
  "group": "Backend",
  "hotkey": "CmdOrCtrl+Shift+D",
  "createdAt": "2026-08-24T18:00:00.000Z",
  "updatedAt": "2026-08-24T18:00:00.000Z"
}
```

`hotkey` is an optional Tauri accelerator string (`null` when no shortcut is assigned). Up to 200 automations with up to 100 steps each are supported; commands are limited to 16 KB and captured output is truncated at 20,000 characters.

A timed automation is a separate record in `~/.easyalias/timed-automations.json` that points at an automation by id:

```json
{
  "id": "uuid",
  "automationId": "uuid",
  "triggerKind": "clock",
  "time": "09:00",
  "days": ["mon", "tue", "wed", "thu", "fri"],
  "enabled": true,
  "createdAt": "2026-09-09T22:53:38.237Z",
  "updatedAt": "2026-09-09T22:53:51.643Z",
  "lastRunAt": null,
  "lastRunStatus": null,
  "lastRunOutput": null,
  "lastTriggeredDate": null
}
```

`triggerKind` is `clock`, `sunrise`, or `sunset`; `days` uses lowercase three-letter abbreviations and an empty array means every day.

The Settings record in `~/.easyalias/settings.json`:

```json
{
  "theme": "system",
  "hotkeyBehavior": "window",
  "showSuggestions": true,
  "autostart": false
}
```

## Roadmap

- signed and notarized release automation
- a monochrome/branded tray icon set per platform
- Automations, schedules, shortcuts, and the tray now ship on macOS, Windows, and Linux; the sandboxed Mac App Store edition remains intentionally excluded (see its architecture doc)

## Documentation Layout

| Document | Purpose |
| --- | --- |
| `../README.md` | shared project overview for all platforms |
| `README.md` | macOS usage, installation, and zsh behavior |
| `docs/ARCHITECTURE.md` | macOS technical architecture |

## License

EasyAlias is licensed under the MIT License. See `../LICENSE`.
