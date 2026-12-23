"""Collects the licences of everything built into DrawerStudio.exe:

    python licences.py        writes assets/licences.txt
"""
import collections
import glob
import json
import os
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
TARGET = "x86_64-pc-windows-msvc"
meta = json.loads(subprocess.run(["cargo", "metadata", "--format-version", "1", "--filter-platform", TARGET], cwd=HERE,
                                 capture_output=True, check=True).stdout)
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
used, todo = set(), [meta["resolve"]["root"]]
while todo:   # what is linked in: no build or test tools
    i = todo.pop()
    if i in used:
        continue
    used.add(i)
    todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]

texts = collections.OrderedDict()
names = []
for p in sorted((p for p in meta["packages"] if p["id"] in used and p["source"]), key=lambda p: p["name"].lower()):
    label = "%s %s" % (p["name"], p["version"])
    names.append("%-46s %s" % (label, p["license"] or "see below"))
    folder = os.path.dirname(p["manifest_path"])
    found = [f for pat in ("LICEN[CS]E*", "licen[cs]e*", "COPYING*", "NOTICE*") for f in glob.glob(os.path.join(folder, pat)) if os.path.isfile(f)]
    for f in sorted(set(map(os.path.normcase, found))):
        with open(f, encoding="utf-8", errors="replace") as fh:
            text = "\n".join(l.rstrip() for l in fh.read().replace("\r", "").strip().split("\n"))
        texts.setdefault(text, []).append(label)
for f, label in [(glob.glob(os.path.join(HERE, "../containers/app/target/release/build/manifold3d-sys/*/out/manifold-src/LICENSE"))[0], "Manifold (geometry engine), U2-Net Portable (tracing model)"),
                 (os.path.join(HERE, "../containers/app/assets/fonts/LICENSE-Liberation.txt"), "Liberation fonts")]:
    with open(f, encoding="utf-8", errors="replace") as fh:
        text = "\n".join(l.rstrip() for l in fh.read().replace("\r", "").strip().split("\n"))
    texts.setdefault(text, []).insert(0, label)
with open(os.path.join(HERE, "LICENSE"), encoding="utf-8") as fh:
    own = fh.read().replace("\r", "").strip()
out = ["DRAWER STUDIO", "", own, "", "", "BUILT WITH", "", "Manifold (geometry engine)                     Apache-2.0",
       "Clipper2 (part of Manifold)                    BSL-1.0", "U2-Net Portable (tracing model)                Apache-2.0", "Liberation fonts                               OFL-1.1"] + names
for text, who in texts.items():
    out += ["", "", "=" * 78, ", ".join(sorted(set(who))), "=" * 78, "", text]
with open(os.path.join(HERE, "assets/licences.txt"), "w", encoding="utf-8", newline="\n") as fh:
    fh.write("\n".join(out) + "\n")
kinds = collections.Counter(p["license"] for p in meta["packages"] if p["id"] in used)
print(len(names), "libraries,", len(texts), "licence texts")
print(dict(kinds))
