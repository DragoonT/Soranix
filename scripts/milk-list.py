#!/usr/bin/env python3
"""Makes crates/soranix-native/assets/milkdrop/more.txt.gz: the presets "Get presets" offers.

usage: milk-list.py <presets/converted of the npm package butterchurn-presets 2.4.7> <list-*.tsv...>

The .tsv files are what the test `the_whole_collection` writes to target/milk; only presets that
it calls "good" or "slow" are taken. Each line is the beginning of the file's SHA-256 and its name.
"""
import gzip
import hashlib
import pathlib
import sys

if len(sys.argv) < 3:
    sys.exit(__doc__)
folder = pathlib.Path(sys.argv[1])
rows = [l.split("\t") for f in sys.argv[2:] for l in open(f, encoding="utf-8")]
names = sorted({r[6] for r in rows if r[1] in ("good", "slow")})
lines = [hashlib.sha256((folder / f"{n}.json").read_bytes()).hexdigest()[:24] + "\t" + n for n in names]
to = pathlib.Path(__file__).parent.parent / "crates/soranix-native/assets/milkdrop/more.txt.gz"
to.write_bytes(gzip.compress("\n".join(lines).encode(), 9, mtime=0))
print(len(lines), "presets,", to.stat().st_size, "bytes")
