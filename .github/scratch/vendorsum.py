# Rewrites the hashes of the named files of one vendored crate in its
# .cargo-checksum.json, keeping the file's own one-line format.
import hashlib, json, sys
root = sys.argv[1]
names = sys.argv[2:]
path = f"{root}/.cargo-checksum.json"
text = open(path, encoding="utf-8").read()
data = json.loads(text)
for name in names:
    new = hashlib.sha256(open(f"{root}/{name}", "rb").read()).hexdigest()
    old = data["files"][name]
    assert text.count(old) == 1
    text = text.replace(old, new)
    print(name, old[:12], "->", new[:12])
open(path, "w", encoding="utf-8", newline="").write(text)
json.loads(text)
