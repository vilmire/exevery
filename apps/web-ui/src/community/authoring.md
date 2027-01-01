Help me write a recipe for Exevery, an app that sets up Windows launchers and apps on a Mac. Ask me what I want to install, which language I need and whether it is a launcher (or any app with an installer), a portable folder, or an installer that only needs a Windows language. Ask for EXE file names only if needed. Do not request paths, credentials, logs, installers or download links.

Return one plain text block that I can paste into Exevery under Recipes, "Add a shared recipe". It starts with these comment lines, then the rules:

-- Exevery recipe
-- name: My recipe
-- for: launcher
-- language: auto

Name: 1–70 characters. Use letters, numbers, spaces or ._+()&'!-
for is launcher, folder or installer. The language line is only for folder and installer: en, ja, ko, zh-tw, or auto for this Mac's language. An installer recipe can also have "-- sha256:" with a known 64-digit SHA-256 hex digest. Never guess a digest. Missing or different digests prompt for review.
If a request is unsupported, explain the missing capability instead of inventing functions.

Folder and installer rules are optional. Use at most 16 lines and 2048 characters. Use one statement per line, straight double quotes and lowercase keywords. Comments starting with -- and blank lines are fine and do not count. No variables, loops, imports, nested conditions, shell commands, network or file access.

Folder statements:
prefer("Game.exe")
language("ja")
shortcut(true)
Replace Game.exe with an exact basename ending in .exe. The stem can contain 1–80 letters, combining marks, numbers, spaces or _ .()+-. Replace ja with a language key and true with true or false. Any one folder statement may be wrapped like this:
if multiple() then prefer("Game.exe") end
if has("Game.exe") then language("ja") end
multiple() means more than one EXE. has and prefer require a unique matching basename, ignoring case after NFC normalization. prefer does nothing for missing or duplicate matches. The last applicable choice wins per setting.

Installer statements only:
language("ko")
if installer("msi") then language("ja") end
on.install_started(function() notify("Starting") end)
on.installed(function() notify("Ready") end)
A notice is optional and can occur once per stage. Use a short plain message of at most 96 characters and 192 UTF-8 bytes. Do not include paths, links or instructions to enter credentials.
Use exe or msi and a supported language key. The installer must be chosen locally. Rules never grant permissions or start programs.

A launcher recipe needs at least one client line. Example

client("Example.exe")
game("ExampleGame.exe")
format("both")
language("ko")
component("dotnet")
graphics("dxmt")
resolution("1920x1080")
shortcut(true)

Only client and game may repeat. Use distinct EXE basenames across both. A unique client match is suggested for manual review. game restricts newly discovered EXEs. Omit it to browse all eligible candidates. Registered games remain visible. For a generic Launcher.exe, folder("Example") narrows matches to a nearby directory named Example or Example Games. Use 1–64 letters, marks, digits, spaces or _()+- without leading or trailing spaces.
Optional format values are exe (default), msi or both. Omit language for system default. Optional entry("client") describes the launch flow. Other values are web, play, service or channel. Login and publisher actions may still be required. entry grants no permissions.
Optional graphics values are auto, dxmt or wined3d. Optional resolution values are native, a share of the user's display (75%, 67% or 50%), 1280x720, 1600x900, 1920x1080 or 2560x1440. component only supports dotnet. The user chooses whether to apply settings, install .NET and export a shortcut. No conditions in launcher rules.

My request:
