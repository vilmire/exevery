# The Mac app

The native window around `apps/web-ui`. It shows the page in a WKWebView, runs `exevery-core` for it over a bridge on loopback, and does what only a Mac app can do: windows, menus, displays and files.

`scripts/build-app.sh` in the root builds the whole app. For work on the interface, start the page and the shell apart:

```sh
cd apps/web-ui && pnpm dev
```

```sh
cd apps/macos-shell
EXEVERY_WEB_UI_DEV_SERVER=http://127.0.0.1:5174 swift run ExeveryMacShell
```

Without `EXEVERY_WEB_UI_DEV_SERVER` the shell loads `apps/web-ui/dist/index.html`, which `pnpm build` makes.

## Layout

| Target | |
|---|---|
| `ExeveryMacShell` | The entry point |
| `ExeveryMacShellApp` | The window, menus and web view |
| `ExeveryMacShellCore` | The bridge and everything behind it |

`ShellBridgeFeature` and `ShellAppPart` are where an app built on this one adds routes and windows.

## The page

- It loads as a `file://` URL, with read access to `dist/` only.
- When it cannot load, the shell shows a status page of its own (`ShellStatusPageRenderer`). Status pages and `EXEVERY_SHELL_WEB_CONTENT` log lines never contain tokens or paths.
- Native surfaces take their colours from `ShellAppearance.swift`, which mirrors `apps/web-ui/src/tokens.css`.

## The bridge

- It binds loopback only and asks for the token of this start on every request (`exevery_bridge`, `exevery_bridge_url` and `exevery_bridge_token` in the page's address). Port `0` lets macOS choose the port.
- Requests become `exevery-core` commands. Failures are `{ ok: false, error: { code, message } }` with an HTTP error status.
