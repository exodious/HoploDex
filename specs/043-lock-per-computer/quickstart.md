# Quickstart: Locking Is a Setting of This Computer

Run through `scripts/dev-container.sh` (CLAUDE.md); the sandbox is `scripts/human-testing.sh`, which never touches the real databases or `machine.json`.

1. **Defaults.** Start the sandbox with no `lock` in its `machine.json`. Open a database: Database settings shows Locking beside Documents, above the "This computer" heading, 10 minutes, screen lock on (or unavailable where the system doesn't report it). Without touching anything for 10 minutes (or with `HOPLODEX_E2E_IDLE_MINUTE_SECONDS` scaled in an e2e build) it locks.
2. **One setting, every database.** Choose 2 minutes, close, open another database: it locks after 2.
3. **No Off, no other number.** The select offers 1, 2, 5, 10, 15, 30; there is no checkbox for the idle lock.
4. **No backup due.** Change the time and close: no backup is made on its account.
5. **The notice.** Give the sandbox a `machine.json` from the earlier version: the chooser shows the notice once; start again, it is gone. Start with an empty sandbox: no notice.
6. **The upgrade.** `scripts/human-testing.sh --older` opens "Older collection"; after its upgrade `collection_settings` has no lock columns and everything else is as it was.
7. **An older HoploDex** opening the upgraded file shows the newer-version message and changes nothing.
