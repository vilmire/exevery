# apps/

| Package | Language | What it is |
|---|---|---|
| [`macos-shell/`](macos-shell/README.md) | Swift | The native window. It shows `web-ui` and runs `exevery-core` for it over a local bridge. |
| [`web-ui/`](web-ui/README.md) | TypeScript | The interface. It uses the bridge and repeats none of the core's logic. |
| `exevery-metal-runner/` | Swift | Starts an app's Wine and owns its processes. Also `exevery-dxmt-pipeline`, which prepares DXMT's shader pack after a session. |
| `drive-support/` | Swift | Shared rules for identifying external drives and assigning Windows drive letters. |
