# The interface

Vite and TypeScript. On its own it runs against a mock bridge with fixtures; nothing native is started.

## Run

```sh
cd apps/web-ui
pnpm install
pnpm dev
```

The dev server binds to `127.0.0.1:5174`. `pnpm build` checks the types and writes `dist/`.

## Launcher data

Edit the bundled Luau declarations, then run `node launcher-data.mjs` here.
Commit the generated JSON alongside the declarations. Check the two agree
with `node launcher-data.mjs --check`.

- `profiles/*/settings.luau` supplies names, sign-in settings and setup steps.
- Each file under `exevery-core/src/container/launcher_recipes/` defines one
  client's launch, registration, artwork and runner rules. `order.txt` lists
  the defaults. `launcher_library.luau`, `runner_policy.luau` and
  `src/community/libraryRules.luau` compose those modules.
- The paired discovery script lives in the profile's `library.luau` or in
  `src/community/launchers/library/`. Discovery runs in a separate sandbox
  with the installation's existing drive grant.
- `src/community/distribution.luau` contains publisher download policies.

Only bundled declarations enter this build. An installation can pin an
independently signed module and scan in `launcher-recipe.json` after review.
Imported recipes cannot register global link schemes, grant certificate trust
or add support log locations.

## Bridge modes

- `mock`, the default: answers from fixtures.
- `shell-http`: the Mac app's bridge, over HTTP on this Mac only. The address must be `http://127.0.0.1:<port>` or `http://localhost:<port>`, and every request carries the token of this launch.
- `test`: a bridge that the caller supplies.

`src/bridge/client.ts` reads the mode, address and token from the page's address or, for the dev server, from the environment:

```text
VITE_EXEVERY_BRIDGE_MODE=mock|shell-http|test
VITE_EXEVERY_BRIDGE_URL=http://127.0.0.1:<port>
VITE_EXEVERY_BRIDGE_TOKEN=<per-launch-token>

?exevery_bridge=mock|shell-http|test
?exevery_bridge_url=http://127.0.0.1:<port>
?exevery_bridge_token=<per-launch-token>
```
