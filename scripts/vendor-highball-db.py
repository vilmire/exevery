#!/usr/bin/env python3
"""Vendor a pinned highball-db snapshot into exevery-core/data/highball-db/.

Usage (run with `python3 -I`, the input is downloaded data):

    python3 -I scripts/vendor-highball-db.py <extracted-tarball-dir> <commit-sha> <tarball-sha256>

The tarball is GitHub's source archive for that commit:
https://codeload.github.com/gauthierpiarrette/highball-db/tar.gz/<commit-sha>

What is copied, and why only this:

- db/games/*.json and recipes/games/*.json (CC0-1.0) are bundled verbatim,
  one entry per file, sorted by id, into games.json. Nothing is rewritten
  here; deciding what a field means on Exevery's runtime is exevery-core's job
  (`community_recs.rs`), where it is tested.
- db/anticheat.json (MIT, derived from Are We Anti-Cheat Yet?) is copied
  verbatim, with its licence file.
- db/derived/ is ODbL (share-alike) and is never copied. The script refuses
  to run if anything it writes would come from it.
"""
import json
import pathlib
import shutil
import sys

REPO = "https://github.com/gauthierpiarrette/highball-db"


def main() -> int:
    if len(sys.argv) != 4:
        print(__doc__, file=sys.stderr)
        return 2
    src = pathlib.Path(sys.argv[1]).resolve()
    commit, tarball_sha = sys.argv[2].strip(), sys.argv[3].strip()
    if len(commit) != 40 or len(tarball_sha) != 64:
        print("commit must be a full 40-char sha, tarball sha256 64 hex chars", file=sys.stderr)
        return 2
    dest = pathlib.Path(__file__).resolve().parent.parent / "exevery-core/data/highball-db"
    dest.mkdir(parents=True, exist_ok=True)

    def load_dir(rel: str) -> list:
        d = src / rel
        if "derived" in d.parts:
            raise SystemExit("refusing to read db/derived (ODbL)")
        out = [json.loads(p.read_text(encoding="utf-8")) for p in sorted(d.glob("*.json"))]
        return sorted(out, key=lambda e: e["id"])

    bundle = {
        "source": REPO,
        "commit": commit,
        "tarball_sha256": tarball_sha,
        "license": "CC0-1.0",
        "note": "Verbatim db/games and recipes/games entries from highball-db at the commit above. db/derived (ODbL) is deliberately not included.",
        "games": load_dir("db/games"),
        "recipes": load_dir("recipes/games"),
    }
    (dest / "games.json").write_text(
        json.dumps(bundle, ensure_ascii=False, indent=None, separators=(",", ":"), sort_keys=True) + "\n",
        encoding="utf-8",
    )
    shutil.copyfile(src / "db/anticheat.json", dest / "anticheat.json")
    shutil.copyfile(src / "db/anticheat.LICENSE", dest / "anticheat.LICENSE")
    shutil.copyfile(src / "db/LICENSE", dest / "LICENSE-CC0")
    print(f"vendored {len(bundle['games'])} games, {len(bundle['recipes'])} recipes at {commit}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
