# profiles/common/

Files that every profile and every app uses.

| File | |
|---|---|
| `cjk-font-fix.sh` | Fonts for Korean, Japanese and Chinese text |
| `dotnet48-install.sh` | Puts Microsoft .NET Framework 4.8 into a Windows environment |
| `ddraw/ddraw.ini` | Default settings of cnc-ddraw, for old DirectDraw games |
| `fonts/` | Licences of the fonts put into Windows environments |

`ddraw/ddraw.dll` and `ddraw/Shaders/` are not in Git. The build fetches them from
the [cnc-ddraw](https://github.com/FunkyFr3sh/cnc-ddraw) release and checks them:

```sh
scripts/fetch-classic-runtime-assets.sh
```
