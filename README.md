# Exevery Community

Exevery Community runs Windows games and programs on Macs with Apple silicon.
You can install Steam, Battle.net or Epic Games, run a Windows installer, or
open a portable app. Each app has its own Windows environment.

This is the source-available edition of [Exevery](https://exevery.app).
See the [user guide](docs/user-guide/README.md) for setup and controls.

## How it works

```text
Exevery Community.app  apps/macos-shell showing apps/web-ui
  exevery-core          apps, settings, the Windows runtime
  exevery-metal-runner  starts Wine for one app and owns its processes
    ARM64 Wine + FEX    Wine runs natively. FEX translates x86 and x64 code.
      DXMT              Direct3D 10, 11 and 12 on Metal
      mtld3d            Direct3D 8 and 9 on Metal
```

## Build it

Start with an Apple silicon Mac running macOS 26.4 or later. Install these tools before building.

- Xcode Command Line Tools with Swift 6 (`xcode-select --install`)
- Python 3 for the launcher URL schemes
- [Rust](https://rustup.rs) (tested with 1.100.0)
- MinGW-w64 for the Windows task helper (`brew install mingw-w64`)
- [Node.js 22](https://nodejs.org) and pnpm (`corepack enable pnpm`)

Run these commands from the repository root. You can build and open the app without an Apple developer account, sign-in or licence key.

```sh
scripts/build-app.sh
open "build/Exevery Community.app"
```

The build downloads Rust and Node packages, [cnc-ddraw](https://github.com/FunkyFr3sh/cnc-ddraw)
for DirectDraw games and [macmon](https://github.com/vladkens/macmon) for system
readings. It checks both release archives against pinned SHA-256 hashes and
signs the app locally. After a rebuild, macOS may ask for permissions again.

On first launch, click **Install** in the Library to download the Windows
runtime (about 300 MB). The app checks it against the
[bundled manifest](runtimes/exevery-macos-arm64-fex-wine-v1/runtime-manifest.example.json).
Microsoft .NET Framework 4.8 is a separate, optional download (about 170 MB).

## Where things are

| Folder | |
|---|---|
| [`exevery-core/`](exevery-core/README.md) | The Rust core and its command line |
| [`apps/`](apps/README.md) | The Mac app, its interface and the runner |
| `profiles/` | Luau scripts for installing launchers and reading their game libraries |
| `runtimes/` | The pinned runtime manifest and settings. Runtime sources live in `exevery-runtime`. |
| `docs/user-guide/` | [The help](docs/user-guide/README.md), as pages |
| `scripts/` | The build, and what refreshes the bundled data |

## Contributions and licence

When submitting a change, please confirm that we may also use it in the official
Exevery app.

The source of Exevery Community is available under the [PolyForm Shield License 1.0.0](LICENSE).
It gives no right to the name Exevery or its logo. Third-party parts keep their
own licences. See [third-party notices](THIRD_PARTY_NOTICES.md).

Required Notice: Copyright 2026 RacoLab (https://exevery.app)
