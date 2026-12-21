# Linux development build

The dev branch includes a GPUI task list and a local SQLite profile. Close the window to quit. The process does not run in a tray. The last selected profile is reopened at launch. When the Secret Service tool is installed at /usr/bin/secret-tool, Hina attempts to save the bearer credential there. Otherwise sign in again to sync. The private profile directory is accessible to the current OS user. SQLite task content is not encrypted in this build.

Use Account to select the local profile or sign in with a personal account. See [server setup](https://github.com/yrmuq/hina-server/blob/dev/docs/development.md). Keep a backup before testing. A new hostname uses a new profile. Finish sync before moving a server. A conflicting task is set aside as a local draft. Save it as a new private task while keeping the server version intact.

The development AppImage is built for x86_64 on Ubuntu 26.04. It requires compatible system libraries and a working graphics driver. Native X11 startup is checked in CI. Native Wayland, Flatpak, notifications, image selection and a full localization catalog still need verification or implementation.

Use Import ICS to preview a UTF-8 VTODO file up to 2 MB. Confirmation accepts up to 2,000 entries. The importer keeps task titles, dates, text, completion, URLs and simple daily recurrence. It skips existing import UIDs, unsupported recurrences and exceptions. Time and alarm information is omitted.
