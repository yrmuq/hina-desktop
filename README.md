<div align="center">

<img src="assets/logo.webp" alt="Hina" width="128">

# Hina Desktop

</div>

---

> [!NOTE]
> Active development on `dev`. Keep a backup of local encrypted profiles before upgrading.

---

Hina Desktop is a native Linux client for the Hina task planner built with Rust and GPUI. It provides Planify-inspired task management, local encrypted SQLite storage, offline-first delta synchronization with [Hina Server](https://github.com/yrmuq/hina-server), and clean exit on window close with no background tray.

<table align="center"><tr><td align="center"><img src="assets/screenshot-dark.webp" alt="Dark Theme"><br>Dark Theme</td><td align="center"><img src="assets/screenshot-light.webp" alt="Light Theme"><br>Light Theme</td></tr></table>

---

## Features

- **Daily planning** — see timed tasks, move overdue tasks to today with undo, and browse upcoming work by date.
- **Projects** — browse a project and its subprojects in one list. Collapse sections or add a task directly to a specific subproject. The resizable task editor opens over the list.
- **Full recurrence & reminders** — scheduled and after-completion rules (custom interval, weekdays, last day of month, end date, max count), overdue missed badge (`×N`), and Days/Hours/Minutes reminders.
- **Rich task details** — Markdown preview, subtasks, immutable comments, priorities (P1–P4), task & project colors, full Unicode Emoji picker tracked via Renovate, clickable web links, local/SMB/NFS links with configurable path prefix mappings, clipboard/file/HTTPS image attachments.
- **Offline-first & domain-change safe** — local AES-256-GCM encrypted SQLite, Secret Service token storage, cryptographic `serverId` verification before switching server domains, built-in integration token (n8n/MCP) and active session management.
- **Native desktop experience** — Light, Dark, and System themes; `English.ini` and `Russian.ini` catalogs with live switching and Auto locale detection; opt-in login autostart; `--quick-add` shortcut mode; ICS import; exits cleanly when the window closes.

---

<details>
<summary><h2>Controls & Shortcuts</h2></summary>

| Input | Action |
|---|---|
| Click a task | Edit its title, description and properties in the side pane. |
| Back or click outside the editor | Save changes and close. If validation fails, the editor stays open. |
| Editor menu → Discard changes | Close without saving the current form. Previously saved subtask actions remain in effect. |
| Drag a pane boundary | Resize the sidebar or the task editor. Hina remembers both widths. |
| Drag a task or use the arrows on hover | Change task order in manual sorting mode. |
| Settings | Choose the theme, compact rows, completed task visibility, reminder defaults and notification privacy. |

</details>

---

## Installation & Usage

### Architecture & Format Support

| Format | x86_64 | arm64 |
|---|---|---|
| AppImage | ❌ | ❌ |
| Flatpak | ❌ | ❌ |

| Format | Native Wayland | Native X11 |
|---|---|---|
| AppImage | Unverified | Unverified |
| Flatpak | Unverified | Unverified |

### Release Scheme

Manual releases will publish AppImage and Flatpak assets to GitHub [Latest](https://github.com/yrmuq/hina-desktop/releases/latest) ([all releases](https://github.com/yrmuq/hina-desktop/releases)) once Flatpak signing and release verification are enabled.

See [docs/errors.md](docs/errors.md) for error codes.

---

## License & Attribution

[GNU General Public License v3.0](LICENSE)

See [third-party notices](assets/NOTICE) for the font and icon licenses.

| Component | Upstream | License | Integration Details |
|---|---|---|---|
| Cantarell | [GNOME/cantarell-fonts](https://gitlab.gnome.org/GNOME/cantarell-fonts) | OFL-1.1 | Embedded interface font |
| Lucide and Feather | [lucide-icons/lucide](https://github.com/lucide-icons/lucide) | ISC and MIT | Interface icons |
