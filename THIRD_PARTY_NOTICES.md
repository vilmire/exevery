# Third-Party Open Source Software Notices

Exevery Community incorporates and interacts with open-source software components across its macOS host runtime, Rust core (`exevery-core`), DirectX-to-Metal/Vulkan translation layer, and support for classic games.

We gratefully acknowledge the authors and contributors of the projects listed below.

---

## 1. FEX-Emu (x86 / x86_64 to ARM64 CPU Emulation)

- **Component:** FEX-Emu (`FEXInterpreter`, `FEXLoader`, `FEXServer`, `libFEXCore`)
- **License:** MIT License
- **Upstream:** <https://github.com/FEX-Emu/FEX>

```text
MIT License

Copyright (c) FEX-Emu Contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

---

## 2. Wine (Windows API Compatibility Layer)

- **Component:** Wine (`wine`, `wine64`, `wineserver`, and Wine dynamic libraries/DLLs)
- **License:** GNU Lesser General Public License v2.1 or later (`LGPL-2.1+`)
- **Upstream:** <https://gitlab.winehq.org/wine/wine>

### LGPL-2.1+ Source Code Offer & Reference Note
Wine is licensed under the GNU Lesser General Public License version 2.1 (or, at your option, any later version). Wine is executed as a separate process and dynamically linked library collection within the runtime environment. Unmodified upstream source code is available from WineHQ (<https://gitlab.winehq.org/wine/wine>), and the exact build scripts, package versions, and any corresponding source code for LGPL/GPL components distributed with Exevery Community runtime images are available upon request or in the source archive linked from <https://exevery.app/open-source> for at least three (3) years from the date of distribution. Users remain free to replace or relink the LGPL libraries. Work on a separate copy of the runtime because the app checks the installed files against the verified download.

### GnuTLS and the libraries it links

The ARM64 runtime ships GnuTLS 3.8.13 (LGPL-2.1-or-later) with Nettle,
Hogweed, GMP, Libidn2, Libunistring, Libtasn1, libintl and p11-kit, from the
Mach9 v0.4.0 bundle. Exevery uses the LGPL option for Nettle, GMP, Libidn2 and
Libunistring. The component notices, the LGPL 2.1, LGPL 3 and GPL 3 texts and the BSD and
Unicode notices are in the runtime, in `wine/licenses/gnutls`.

### Media playback in the ARM64 runtime

Wine uses GStreamer 1.28.8 (core, base, good, bad, ugly and gst-libav),
GLib 2.86.3 and the GStreamer Meson port of FFmpeg, with the LGPL 2.1
or later option. Mach9 v0.4.0 disables GPL features, FFmpeg version 3
features and nonfree codecs. The source archive contains the selected
plugin and codec options in `bin/build-gstreamer.sh` in the Mach9 archive.
It also includes the GLib wrap patches and proxy-libintl 0.5 (LGPL 2 or
later), linked statically by the GLib and GStreamer build. The source
offer identifies the exact archives, dependencies and license texts.

---

## 3. DirectX / Vulkan / Metal Graphics Translation Layer

### DXMT (Direct3D 10/11/12 to Metal Translation Layer for Wine)
- **Component:** DXMT (`d3d10core.dll`, `d3d11.dll`, `dxgi.dll`, `winemetal.dll`, `winemetal.so`, and DXMT's Direct3D 12, `lib/wine/d3d12/dxmt/aarch64-windows/d3d12.dll`, used for a program only when it is chosen for that program)
- **License:** GNU Lesser General Public License 2.1 or later (`LGPL-2.1+`). DXMT was MIT-licensed before upstream relicensed it; see its `LICENSE` and `LICENSE.OLD`.
- **Copyright:** Feifan He for CodeWeavers, and DXMT contributors
- **Upstream:** <https://github.com/3Shain/dxmt>; the ARM64 runtime builds <https://github.com/athei/dxmt> at `10e27ae` plus the patch series `patches/DXMT_SERIES` in the runtime's source. Its Direct3D 12 is brought up to 3Shain/dxmt `feat/d3d12-11` (`4e7b2c7`) by `dxmt-d3d12-3shain-arm64.patch`; the other `dxmt-d3d12-*` patches and most of the series are Exevery's own changes, released under the same licence.
- **Source:** the modified DXMT source (pinned commit plus every patch in the series) is in the runtime's source; see section 14.

### DXVK (code in DXMT)
- **Component:** parts of DXMT are derived from DXVK, as the headers of those source files say. The runtime does not contain DXVK itself.
- **License:** Zlib License (`Zlib`)
- **Upstream:** <https://github.com/doitsujin/dxvk>

```text
Copyright (c) 2017 Philip Rebohle
Copyright (c) 2019 Joshua Ashton

This software is provided 'as-is', without any express or implied
warranty. In no event will the authors be held liable for any damages
arising from the use of this software.

Permission is granted to anyone to use this software for any purpose,
including commercial applications, and to alter it and redistribute it
freely, subject to the following restrictions:

1. The origin of this software must not be misrepresented; you must not
   claim that you wrote the original software. If you use this software
   in a product, an acknowledgment in the product documentation would be
   appreciated but is not required.
2. Altered source versions must be plainly marked as such, and must not be
   misrepresented as being the original software.
3. This notice may not be removed or altered from any source distribution.
```

### mtld3d (Direct3D 9 to Metal Translation Layer for Wine)
- **Component:** mtld3d (`lib/wine/d3d9/mtld3d`: `d3d9.dll`, `mtld3d.dll`, `mtld3d.so`), the ARM64 runtime's default Direct3D 9, and `lib/wine/d3d8/mtld3d` (`d3d8.dll`, 32-bit), its Direct3D 8
- **License:** Zlib License (`Zlib`); the full text ships as `licenses/mtld3d/LICENSE`
- **Upstream:** <https://github.com/athei/mtld3d>, release `v0.19.0` (`c6351232ec5d`). `d3d8.dll`, `d3d9.dll`, `mtld3d.dll` and `mtld3d.so` are altered versions, built by Exevery from that tag with `patches/mtld3d/` in the runtime's source (the crash handler tells its own faults from others' by address instead of asking `dladdr`; presents go through Exevery's present interface; the mode list follows a chosen primary display; the frame rate limit and vsync follow the launcher; a 16-bit back buffer has 16-bit pixels; a frame rate limit above the display's rate is held); the runtime marks them in `licenses/mtld3d/MODIFIED`

```text
Copyright (c) 2026 Alexander Theissen
```

### Mesa KosmicKrisp (Vulkan on Apple Metal)
- **Component:** KosmicKrisp Vulkan driver, from Mesa
- **License:** MIT License (`MIT`)
- **Upstream:** <https://gitlab.freedesktop.org/mesa/mesa>; built from <https://github.com/athei/mesa> at `3e9849f7ba2f` with Exevery's changes

```text
Copyright 2025-2026 LunarG, Inc.
Copyright 2025-2026 Google LLC
Copyright © 2022 Collabora Ltd. and Red Hat Inc.
Copyright (c) the Mesa contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice (including the next
paragraph) shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

---

## 4. Rust Crates (`exevery-core`)

The direct dependencies in [Cargo.toml](exevery-core/Cargo.toml) have the following licences.

- **MIT or Apache-2.0** — anyhow, clap, libc, regex, roxmltree, serde, serde_json, serde_yaml, sha2, unicode-normalization
- **MIT** — bson, cab, cfb, mlua, rusqlite, zstd

The bundled C library libzstd uses the BSD-3-Clause licence. See section 13 for Luau.

---

## 5. cnc-ddraw (DirectDraw for old games)

- **Component:** `profiles/common/ddraw/ddraw.dll`, with settings in `ddraw.ini`
- **License:** MIT License (`MIT`)
- **Upstream:** <https://github.com/FunkyFr3sh/cnc-ddraw>, release v7.1.0.0

### Screen-filter shaders (`profiles/common/ddraw/Shaders/`)
Taken unmodified from the same cnc-ddraw release, which packages them from <https://github.com/libretro/glsl-shaders>. Each file keeps its license header.
- `interpolation/fsr.glsl`, `interpolation/fsr.glsl.pass1` — MIT License (port of <https://www.shadertoy.com/view/stXSWB>)
- `xbr/xbr-lv2-noblend.glsl` — MIT License, Copyright (C) 2011-2016 Hyllian
- `crt/crt-lottes-fast-no-warp-bilinear.glsl` — The Unlicense (public domain), Timothy Lottes

---

## 6. Recall (Wine and DXMT integration patches)

- **Component:** integration patches applied to Wine and DXMT in the runtime
  (`patches/` in the runtime's source), re-made for the ARM64 engine except the
  first: `wine-portable-directory-boolean` (unchanged), `wine-v1-canvas-arm64`,
  `wine-mouselook-arm64`, `wine-server-registry-save-arm64`, `wine-ntdll-syscall-log-arm64`,
  `wine-win32u-display-log-arm64`, `wine-winemac-activation-arm64`, `wine-audio-devices-arm64`,
  `wine-service-security-arm64`, `wine-media-foundation-arm64`; from Recall's v1 DXMT patches,
  `dxmt-canvas-arm64`, `dxmt-latency-threads-arm64`, `dxmt-release-shader-ir-arm64`,
  `dxmt-prepare-shaders-arm64`, `dxmt-defer-shader-write-arm64`, `dxmt-present-pacing-arm64`,
  `dxmt-shader-cache-background-writer-arm64` and `dxmt-shader-pack-arm64`; and
  `dxmt-metalfx-upscaling-arm64` and `dxmt-gpu-errors-arm64`;
  plus exevery-core settings modelled on Recall's (`portable_network.h`,
  `portable_korea.h`, browser links, Battle.net's large-address flag); the shader preparation
  tools `pipeline_prepare.m` and `pipeline_warm.m` (runtimes before r56 ship Recall's own,
  unchanged; see below), and
  `exevery-dxmt-pipeline`, Exevery's adaptation of `scripts/portable_pipeline.swift`
  (`apps/exevery-metal-runner/Sources/ExeveryDxmtPipeline/`), and Recall's Save Logs
  (`LogCleaner.swift`, `LogBundle.swift`): its redaction rules and placeholders are ported to
  Rust in `exevery-core/src/redaction.rs`, its bundle layout (newest first under a 25 MB cap,
  repeated-line collapse, `Summary.txt`, `index.json`, `README.md`, no crash dumps) in
  `exevery-core/src/support_bundle.rs`
- **ARM64 rewrites:** from revision r56 the ARM64 runtime applies Exevery's own versions of some of
  these, written with Recall's code in view:
  - `wine-server-registry-save-arm64`, `wine-service-security-arm64` and `dxmt-gpu-errors-arm64`;
  - in `wine-audio-devices-arm64`, the Core Audio part (the mmdevapi part is still Recall's);
  - in `wine-media-foundation-arm64`, the AAC signalling and H.264 packet conversion (the rest is
    still Recall's);
  - in `dxmt-metalfx-upscaling-arm64`, the D3D11 temporal dispatch, NGX evaluation and motion vector
    pass (the AMD FidelityFX RCAS sharpening pass and the rest are still Recall's);
  - in `dxmt-shader-pack-arm64`, the load limit and the recipe order (the rest of the pipeline cache
    is still Recall's);
  - the shader preparation tools (`src/dxmt-pipeline/` in the runtime's
    source, Apache-2.0, with Recall's notice), which replace Recall's own
- **License:** Apache License 2.0 for Recall itself; each patch keeps the terms of the code it
  modifies (Wine and DXMT: GNU LGPL 2.1 or later)
- **Upstream:** <https://github.com/AsherJN/recall> (patches taken from Recall 1.1.0, 1.3.0 and
  1.6.6; shader preparation tools from commit `baea068367bfcd5ef209fcc8066e103a50b8a655`)

```text
Recall
Copyright 2026 Joshua Asher Nelson

Originally created by Joshua Asher Nelson.
Original project: https://github.com/AsherJN/recall
```

---

## 7. SDL_GameControllerDB (community game controller mappings)

- **Component:** the "Mac OS X" platform lines of `gamecontrollerdb.txt`, vendored unmodified
  apart from selecting those lines and sorting them
  (`exevery-core/resources/sdl-gamecontrollerdb/gamecontrollerdb-macos.txt`, with its `LICENSE`
  alongside) and written into each prefix's `winebus\Map` registry key
- **License:** zlib License (`Zlib`)
- **Upstream:** <https://github.com/mdqinc/SDL_GameControllerDB> (commit
  `4e87e3c6c2574f49e1cdf8526b6f829b61e5ccb3`; refreshed with
  `scripts/refresh-sdl-gamecontrollerdb.sh`)

```text
Copyright (C) 1997-2025 Sam Lantinga <slouken@libsdl.org>

This software is provided 'as-is', without any express or implied
warranty.  In no event will the authors be held liable for any damages
arising from the use of this software.

Permission is granted to anyone to use this software for any purpose,
including commercial applications, and to alter it and redistribute it
freely, subject to the following restrictions:

1. The origin of this software must not be misrepresented; you must not
   claim that you wrote the original software. If you use this software
   in a product, an acknowledgment in the product documentation would be
   appreciated but is not required.
2. Altered source versions must be plainly marked as such, and must not be
   misrepresented as being the original software.
3. This notice may not be removed or altered from any source distribution.
```

---

## 8. Windows Runtime Redistributables (`exevery-core/src/redist.rs`)

Exevery does not ship Microsoft's Visual C++ or Visual Basic 6 runtimes. On
the user's machine, `exevery-core redist ensure` downloads them from Microsoft
(or a mirror holding the same, sha256-pinned bytes) and unpacks the needed
DLLs without running any installer. Those files remain Microsoft's and are
governed by Microsoft's redistributable license terms.

### Winetricks (data only)
- **Used for:** download URLs, sha256 pins, which DLLs come out of which
  redistributable. Facts were re-expressed as a Rust table; no winetricks code
  is copied, linked or run.
- **License:** GNU Lesser General Public License v2.1 or later
- **Upstream:** <https://github.com/Winetricks/winetricks> (`src/winetricks`,
  verbs `vcrun6`, `vcrun2005`/`mfc80`, `vcrun2008`/`mfc90`, `vcrun2010`,
  `vcrun2012`, `vcrun2013`, `vcrun2022`, `vcrun2026`)

### `cab` and `cfb` Rust crates (linked into `exevery-core`)
- **Used for:** reading cabinet files (MSZIP, LZX via `lzxd`) and MSI compound
  files in-process.
- **License:** MIT (`cab`, `cfb`); MIT OR Apache-2.0 (`lzxd`)
- **Upstream:** <https://github.com/mdsteele/rust-cab>,
  <https://github.com/mdsteele/rust-cfb>, <https://github.com/Lonami/lzxd>

```text
MIT License

Copyright (c) 2017 Matthew D. Steele

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

---

## 9. Highball engine (Wine fixes)

- **Component:** from the repository's `patches/`, 0018 (commit charge,
  `wine-ntdll-macos-commit-charge-footprint.patch`), 0019 (CredEnumerate,
  `wine-advapi32-credenumerate-empty-keychain.patch`) and, as the model for an ARM64 fix of the
  same fault, 0026 (UTC+3 time zones, `wine-ntdll-timezone-utc3-names-arm64.patch`), in
  `patches/wine/` in the runtime's source
- **License:** GNU Lesser General Public License 2.1 or later (`LGPL-2.1+`), as Wine
- **Upstream:** <https://github.com/gauthierpiarrette/highball-engine> at commit
  `4876678f63206f8f6b4e2c127011d6f2abbc6ba0`; author Gauthier Piarrette

---

## 10. highball-db (community compatibility notes) and Are We Anti-Cheat Yet?

- **Component:** per-game compatibility notes and recipes (`db/games/`, `recipes/games/`) and the anti-cheat map (`db/anticheat.json`), vendored in `exevery-core/data/highball-db/`
- **Upstream:** <https://github.com/gauthierpiarrette/highball-db>
- **Pinned snapshot:** commit `037b550537c09bc448562a98e20320d5c9f92b18` (2026-11-20), source tarball sha256 `bfcd33b9b6b3a39c97958ea199c24e0705b10818339d6be8fd9267d932a9cb59`; regenerate with `scripts/vendor-highball-db.py`
- **Licenses:**
  - `games.json` (the game entries and recipes): **CC0 1.0 Universal** (public domain dedication; the full text is in `exevery-core/data/highball-db/LICENSE-CC0`). Attribution is not required; we give it anyway: compatibility notes by the highball-db maintainer and its community reporters.
  - `anticheat.json`: **MIT License**, derived by highball-db from [Are We Anti-Cheat Yet?](https://github.com/AreWeAntiCheatYet/AreWeAntiCheatYet). The `macVerdict` readings are highball-db's own. Notice below, also kept beside the file as `anticheat.LICENSE`.
- **Not included:** highball-db's `db/derived/` prediction layer is licensed ODbL (share-alike) and is deliberately not vendored or shipped.
- **Use:** shown on a Steam game's detail panel as a community recommendation, with its provenance. Only the user can apply a recommendation. Apply changes only supported renderer settings and eligible game launch arguments.

```text
The anti-cheat data in db/anticheat.json derives from Are We Anti-Cheat Yet?
(github.com/AreWeAntiCheatYet/AreWeAntiCheatYet). Its MIT license and copyright
notice follow, as required. The macVerdict interpretations are Highball's own.

MIT License

Copyright © 2021 Starz0r, Curve

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

---

## 11. AMD FidelityFX (API headers and RCAS) and Intel XeSS API headers

The Exevery D3D12 upscaler DLLs use the MIT-licensed [AMD FidelityFX SDK
API headers](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/releases/tag/v1.1.4)
and [Intel XeSS API headers](https://github.com/intel/xess/blob/main/doc/xess_sr_developer_guide_english.md#deployment).
The sharpening pass after MetalFX in DXMT's Direct3D 11
(`dxmt-metalfx-upscaling-arm64`, taken from Recall) follows RCAS from AMD's MIT-licensed
[FidelityFX Super Resolution 1.0](https://github.com/GPUOpen-Effects/FidelityFX-FSR/blob/master/license.txt),
Copyright (c) 2021 Advanced Micro Devices, Inc. All rights reserved.
The runtime includes these notices and the MIT license text at
`wine/licenses/d3d12-upscalers/SDK-NOTICES.txt`.

---

## 12. Ed25519 signature check in Exevery's kernel modules

- **Component:** the code `exevery_ntoskrnl.dll` and `fltmgr.sys` verify their licence record with,
  compiled from unmodified copies (`src/exevery-licence/vendor/` in the modules' source,
  whose `ORIGIN.txt` lists each file's sha256)
- **curve25519:** BoringSSL's, as the crate ring 0.17.14 ships it (<https://github.com/briansmith/ring>).
  Copyright 2020 The BoringSSL Authors. Apache License 2.0 (`Apache-2.0`); parts are from the public
  domain ref10 code of SUPERCOP
- **Field arithmetic:** generated by fiat-crypto (<https://github.com/mit-plv/fiat-crypto>), from the same
  crate. Copyright 2015-2020 the fiat-crypto authors. Apache License 2.0 (`Apache-2.0`)
- **SHA-512:** AWS-LC's, as the crate aws-lc-sys 0.47.0 ships it (<https://github.com/aws/aws-lc>).
  Copyright (C) 1995-1998 Eric Young (eay@cryptsoft.com). Apache License 2.0 (`Apache-2.0`)
- The licence texts ship with the runtime in `licenses/exevery-kernel/third-party/`

---

## 13. Community template rules

### luau-web 1.5.1

https://github.com/xNasuni/luau-web

MIT License

Copyright (c) 2026 xNasuni

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

### mlua 0.12.3

The native core uses [mlua](https://github.com/mlua-rs/mlua) to evaluate launcher profiles with Luau.
[MIT license and copyright notices](https://github.com/mlua-rs/mlua/blob/v0.12.3/LICENSE).

### Luau Interop and Luau

https://github.com/xNasuni/luau-interop

MIT License

Copyright (c) 2019-2026 Roblox Corporation
Copyright (c) 1994–2019 Lua.org, PUC-Rio.

Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies
of the Software, and to permit persons to whom the Software is furnished to do
so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

---

## 14. Obtaining Corresponding Source Code (GPL / LGPL Compliance)

For any component distributed with Exevery Community under the GNU General Public License (GPL) or GNU Lesser General Public License (LGPL), you may obtain the complete corresponding machine-readable source code, build scripts, and package manifests from the runtime source archive at <https://exevery.app/open-source> or by emailing support@exevery.app with the runtime revision. All LGPL dynamically linked libraries in the runtime cache and profile directories may be inspected, modified, or replaced by the end user.

## 15. macmon

[macmon 0.13.0](https://github.com/vladkens/macmon) supplies system readings on Apple Silicon.
Copyright (c) 2024 vladkens. The MIT license is included in Resources/macmon-LICENSE.
