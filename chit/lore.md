## Required Behavior

- Closing the last window exits the process so no tray or hidden worker persists.
- Keep the shared client library independent of GPUI so Android can use it without Linux dependencies.

## Compatibility Workarounds

- The zed-async-tar dependency uses legacy xattr and fails on Linux with libc 0.2.192. Remove the compatibility re-export after GPUI updates its archive dependency.

## Local credentials

- Keep rotating credentials in Secret Service. Use an independent per-installation key for local profile payloads so that local-only use works without a keyring. Keep account identity as authenticated data.
- Keep file uploads outside JSON batches. Authenticate local bytes against both profile and image ID. Resume a retry with the previous upload identifier.
