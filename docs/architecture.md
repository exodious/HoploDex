# Architecture

Read only the part your change touches.

| To change | Read | Old section name |
|---|---|---|
| The boundary between frontend and backend, or an error code | [IPC boundary](architecture/ipc.md) | "IPC boundary" |
| The frontend, or how a file drop arrives (`src-tauri/src/drops/`) | [Frontend](architecture/frontend.md) | "Frontend", "File drops" |

**Backend layering.** Two crates. `hoplodex-core` (`src-tauri/core/src/`) is the
backend without Tauri or the desktop shell, so it builds and tests without them:
the database, models, services, sessions and each command area's logic (`ops`).
The app (`src-tauri/src/`) has the `#[tauri::command]` functions, startup, the
platform code and the desktop implementations of the core's traits (file
chooser, consent, passphrase dialog, session events, preview surface). It
re-exports the core's modules under the same paths, so a module named below may
have a part in each. The core's `desktop` feature, on by default, holds what only
the app uses (the OS keyring store, the Flatpak's portals, and the helper
processes' confinement and entry points); CI also lints and tests the core
without it.

| To change | Read | Old section name |
|---|---|---|
| `commands/`, `session/`: a command, or what one open owns | [Commands and the session](architecture/commands-and-session.md) | "Backend layering" |
| `models/`, `services/`: types, validation, domain logic, the passphrase dialog, keyring, sandbox and Flatpak reach, helpers | [Models and services](architecture/models-and-services.md) | "Backend layering" |
| `services/preview/`: showing a document | [Document preview](architecture/preview.md) | "Backend layering" |
| `db/`: creating and opening databases, migrations, the cipher | [The database](architecture/database.md) | "Backend layering" |
| `main.rs`, `app_dirs.rs`, `platform/`, `window_controls/`: startup, directories, OS events, crash handling | [Startup and the platform](architecture/startup-and-platform.md) | "Backend layering" |
| `scripts/licenses/`, `licenses/`: the third-party notices | [Licenses](architecture/licenses.md) | "Backend layering" |
| `flatpak/`, `scripts/flatpak/`: what builds the Flatpak | [Flatpak](architecture/flatpak.md) | "Backend layering" |
