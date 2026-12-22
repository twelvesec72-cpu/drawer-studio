"""Builds the DrawerStudio.exe to publish:

    python release.py

The same as `cargo build --release`, but without this PC's folder names in it.
"""
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
SHARED = os.path.normpath(os.path.join(HERE, "../containers/app"))
home = os.path.expanduser("~")
cargo = os.environ.get("CARGO_HOME", os.path.join(home, ".cargo"))
flags = ["-C", "target-feature=+crt-static"]
# The last match wins, so the most exact comes last.
for path, name in ((home, "home"), (cargo, "cargo"), (SHARED, "case-studio"), (HERE, "app")):
    flags.append("--remap-path-prefix=%s=%s" % (path, name))
env = dict(os.environ, CARGO_ENCODED_RUSTFLAGS="\x1f".join(flags), _CL_="/MT /d1trimfile:" + HERE + "\\")
subprocess.run(["cargo", "build", "--release", "--bins"], cwd=HERE, env=env, check=True)
exe = os.path.join(HERE, "target", "release", "DrawerStudio.exe")
with open(exe, "rb") as fh:
    data = fh.read()
user = os.path.basename(home).encode()
left = set(re.findall(rb"(?i)[ -~]{0,40}users[\\/]+" + re.escape(user) + rb"[ -~]{0,60}", data))
print("%s, %.1f MB" % (exe, len(data) / 1e6))
if left:
    sys.exit("Still names this PC's user folder: %s" % sorted(left)[:5])
