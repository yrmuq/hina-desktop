## Required Behavior

- Closing the last window exits the process so no tray or hidden worker persists.
- Key online profiles by `serverId|accountId` and verify cryptographic server identity (`POST /api/v1/identity/verify`) before sending tokens to a new server domain.
- Never pass user file, SMB, or NFS paths through a shell when launching `xdg-open` or reading clipboard images.

## Compatibility Workarounds

- The `zed-async-tar` dependency uses legacy `xattr` and fails on Linux with `libc 0.2.192`. Remove the `compat/xattr` re-export after GPUI updates its archive dependency.
- GPUI 0.2.2 on Linux only treats fonts whose PostScript name is `NotoColorEmoji` (CBDT bitmap TTF) as color emoji fonts, and `load_family()` removes any font missing ASCII `'m'` from `fontdb` if requested directly via `.font_family(...)`. Bundle pinned `Roboto` (`Regular`/`Medium`/`Bold`) and `NotoColorEmoji.ttf` into the AppImage (`usr/share/hina/fonts`) and keep `.font_family("Roboto")` so `cosmic-text` resolves emojis via fallback cleanly (with `assets/sun.png` for `☀️` so `DejaVu Sans` cannot steal U+2600).

## Local Credentials

- Keep rotating credentials and server proof keys in Secret Service. Use an independent per-installation key (`profiles.key`) for local encrypted SQLite payloads so local-only use works without a keyring.
- Keep file uploads outside JSON batches. Authenticate staged bytes against both profile and image ID and persist upload mappings for safe retries.
