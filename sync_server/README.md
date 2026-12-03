# EasyAlias Sync Server

Keep your aliases and automations the same on all your computers, through a small server that runs on your own hardware, for example a Raspberry Pi. There is no cloud and no account with anyone else.

- Works with EasyAlias for macOS, Linux and Windows.
- Each entry has three choices:
  - **This Mac only** / **This PC only**: never leaves the computer.
  - **All my Macs** / **All my Linux PCs** / **All my Windows PCs**: only computers with the same operating system. Good for shell-specific commands, a zsh alias would not work in `cmd.exe`.
  - **All devices**: every computer, whatever the system. Good for `git`, `docker`, `npm` and the like. Folder paths are sent relative to your home folder (`~/Projects/app`), and each computer builds its own command from them.
- Changes reach your other devices within a second or two.
- If the same entry was changed on two devices, the newer change wins. A device with a wrong clock cannot win by accident: the server corrects its timestamps.
- Every entry keeps its last 20 versions, so you can go back in the dashboard.
- Deleting a synced entry moves it to the Trash on your other devices, so a sync never deletes anything for good.
- Global hotkeys and schedules stay on each device.

## Set up the server

You need Docker with Docker Compose on the server.

```bash
git clone https://github.com/hannesgnann-hub/easyalias.git
cd easyalias/sync_server
cp .env.example .env
nano .env                 # choose your username and password (at least 8 characters)
docker compose up -d
```

That's it. Check that it runs with `curl http://localhost:8787/api/health`.

The data lives in the Docker volume `easyalias-data`.

**Backups:** the server makes a backup every day in `/data/backups` and keeps the newest 14 (`BACKUP_KEEP`). In the dashboard you can make one right away, download it and restore it. Before a restore the server backs up the current state first.

**Sign-in protection:** after 5 wrong passwords within 15 minutes, sign-ins from that address are blocked for 15 minutes. Behind a reverse proxy, set `TRUST_PROXY=1` so the server sees the real address.

**Changing the port:** set `EASYALIAS_PORT` in `.env`, then run `docker compose up -d` again.

**Changing the username or password:** edit `.env` and run `docker compose up -d` again. Every device is signed out and has to connect again with the new login.

**Updating:** run `git pull` and then `docker compose up -d --build`.

## Web dashboard

Open `http://<your-server>:8787` in a browser and sign in with the same username and password. The dashboard shows:

- how many aliases and automations are synced, per operating system and for **All devices**, with search and filters
- every signed-in device with its name, operating system and when it last synced. **Revoke** signs a lost or old device out.
- the latest changes, including what was removed and from which device
- **Remove** next to an entry deletes it on every device. It moves to the Trash in EasyAlias.
- **History** under an entry lists its earlier versions. **Restore** brings one back on every device.
- **Removed** shows deleted entries of the last 90 days, each with **Restore**.
- **Conflicts**: two different entries with the same name, usually created on two devices before they synced. Pick the one to keep.
- a note when a device's clock is wrong
- **Backups**: back up now, download, restore, or restore from a downloaded file

The dashboard updates live when a device syncs.

Browser sessions end when you close the tab or after a week without use. The page loads nothing from other servers and does not run anything from your aliases.

## Connect EasyAlias

1. In EasyAlias, open **Settings → Sync** and switch it **On**.
2. Enter the server address (for example `raspberrypi.local` or `192.168.1.20`), the port (`8787`), and your username and password.
3. Click **Connect**.

When creating or editing an alias or automation, you can now choose **This Mac only**, **All my Macs** or **All devices** (on Linux and Windows: **This PC only**, **All my Linux PCs** / **All my Windows PCs** or **All devices**). New entries default to the computers with the same system. Existing entries stay local until you switch them.

EasyAlias syncs automatically after every change and when it starts. It keeps a connection open to the server, so changes from your other computers arrive right away. Every five minutes it also checks as a fallback. **Sync now** in the settings does it right away. The password is only used to sign in. EasyAlias stores a device token in `.easyalias/sync.json` in your home folder (on macOS and Linux readable only by your user).

If Sync is switched off, EasyAlias shows none of these controls.

## Access from outside your home network

The server speaks plain HTTP, which is fine inside your home network. **Do not open the port to the internet directly.** Instead, use one of these:

- **[Tailscale](https://tailscale.com)** or another VPN: install it on the server and your devices and use the server's VPN address. This is the easiest option.
- **A reverse proxy with HTTPS** (Caddy, Traefik, nginx) in front of the container. Enter the `https://` address in EasyAlias. A path such as `https://example.com/easyalias` works too.

## Without Docker

You need Node.js 20 or newer. There are no other dependencies.

```bash
EASYALIAS_USERNAME=hannes EASYALIAS_PASSWORD=change-me-please node server.js
```

Optional variables:

| Variable | Default | Meaning |
| --- | --- | --- |
| `PORT` | `8787` | Port to listen on |
| `DATA_DIR` | `./data` | Where `store.json` and `backups/` are kept |
| `BACKUP_KEEP` | `14` | Number of backups to keep |
| `TOMBSTONE_DAYS` | `90` | Days to remember deleted entries. Devices offline for longer get a full resync. |
| `TRUST_PROXY` | off | `1` to use `X-Forwarded-For` behind a reverse proxy |

## Development

```bash
npm test
```

### API

| Endpoint | Auth | Purpose |
| --- | --- | --- |
| `GET /api/health` | none | `{ ok, name: "easyalias-sync", protocol: 3 }` |
| `POST /api/login` | none | `{ username, password }` → `{ token }`. Too many failures → `429`. |
| `POST /api/logout` | Bearer token | Signs this device out. |
| `POST /api/sync` | Bearer token | `{ platform, since, clientTime, changes[] }` → `{ revision, fullResync, changes[] }` |
| `GET /api/events?platform=` | Bearer token | Server-Sent Events: `change` with `{ platform, revision }` on every update (`platform=all` for all). |
| `GET /api/overview` | Bearer token | Counts, devices (with `clockOffsetMs`), conflicts, backups and recent changes. |
| `GET /api/items?platform=&deleted=1` | Bearer token | Entries of one platform with their history; `deleted=1` lists removed ones. |
| `POST /api/items/delete` | Bearer token | `{ platform, kind, id }` removes an entry on every device. |
| `POST /api/items/restore-version` | Bearer token | `{ platform, kind, id, index }` makes an earlier version current again. |
| `POST /api/conflicts/resolve` | Bearer token | `{ platform, kind, keepId }` keeps one entry, removes the others with that name. |
| `POST /api/devices/revoke` | Bearer token | `{ id }` signs a device out. |
| `GET /api/backups` | Bearer token | Lists backups. |
| `POST /api/backups/create` | Bearer token | Makes a backup now. |
| `GET /api/backups/download?name=` | Bearer token | Downloads a backup, or the current data without `name`. |
| `POST /api/backups/restore` | Bearer token | `{ name }` or `{ backup }` restores a backup on every device. |

A change is `{ kind: "alias" | "automation", id, updatedAt, deleted, data, scope }`. `scope` is `"platform"` (default, the operating system in `platform`) or `"shared"` (all devices); the answer contains both and tags each change with its scope. When an entry switches scope, the copy in the other space is removed. The dashboard endpoints accept `platform=shared` for entries for all devices. With `clientTime` the server measures how far the device's clock is off and corrects `updatedAt`; timestamps in the future are capped at the server's time. The server keeps an item only if its corrected `updatedAt` is newer than the stored copy, and otherwise sends its own version back. It returns everything with a revision above `since`. When `since` is older than the last clean-up of deleted entries, it answers with `fullResync: true` and every live entry; entries the device knows but that are missing there were deleted. Tokens are stored as hashes. Data is written atomically to `data/store.json`.
