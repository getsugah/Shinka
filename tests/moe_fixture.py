"""Generate a small routing fixture from the known stories260K test file.

The two cloned experts and extended context exercise interfaces only. Never
use this fixture to draw conclusions about quality or model performance.
"""
import hashlib
import io
import struct
import sys
from pathlib import Path

source = Path(sys.argv[1]).read_bytes()
if hashlib.sha256(source).hexdigest() != "270cba1bd5109f42d03350f60406024560464db173c0e387d91f0426d3bd256d":
    raise ValueError("expected the original stories260K.gguf")
stream = io.BytesIO(source)
stream.seek(8)


def number(n):
    return int.from_bytes(stream.read(n), "little")


def string():
    return stream.read(number(8))


def encode(name):
    return struct.pack("<Q", len(name)) + name


def skip(kind):
    if kind == 8:
        string()
    elif kind == 9:
        item_type = number(4)
        for _ in range(number(8)):
            skip(item_type)
    else:
        stream.read([1, 1, 2, 2, 4, 4, 4, 1, 0, 0, 8, 8, 8][kind])


count, keys = number(8), number(8)
metadata = bytearray()
for _ in range(keys):
    pos = stream.tell()
    key = string()
    skip(number(4))
    entry = source[pos:stream.tell()]
    if key == b"llama.context_length":
        entry = entry[:-4] + struct.pack("<I", 16384)
    if "--heads32" in sys.argv[3:]:
        # Keep projected widths unchanged but exercise 32-element Q8 blocks.
        widths = {b"llama.attention.head_count": 2, b"llama.attention.head_count_kv": 1,
                  b"llama.rope.dimension_count": 32}
        if key in widths:
            entry = entry[:-4] + struct.pack("<I", widths[key])
    metadata.extend(entry)
for key, value in [(b"llama.expert_count", 2), (b"llama.expert_used_count", 1)]:
    metadata.extend(encode(key) + struct.pack("<II", 4, value))

tensors = []
for _ in range(count):
    name = string()
    dims = [number(8) for _ in range(number(4))]
    kind = number(4)
    offset = number(8)
    tensors.append((offset, name, dims, kind))

start = (stream.tell() + 31) // 32 * 32
desc, data = bytearray(), bytearray()


def add(name, dims, kind, payload):
    desc.extend(encode(name) + struct.pack("<I", len(dims)))
    for dim in dims:
        desc.extend(struct.pack("<Q", dim))
    desc.extend(struct.pack("<IQ", kind, len(data)))
    data.extend(payload)
    data.extend(bytes(-len(data) % 32))


tensors.sort()
for i, (offset, name, dims, kind) in enumerate(tensors):
    end = start + tensors[i+1][0] if i+1 < count else len(source)
    payload = source[start+offset:end]
    if name.endswith((b"ffn_gate.weight", b"ffn_up.weight", b"ffn_down.weight")):
        if name.endswith(b"ffn_gate.weight"):
            add(name.replace(b"gate.", b"gate_inp."), [64, 2], 0, struct.pack("<128f", *([0.01]*64 + [-0.01]*64)))
        add(name.replace(b".weight", b"_exps.weight"), dims + [2], kind, payload * 2)
    else:
        add(name, dims, kind, payload)
header = source[:8] + struct.pack("<QQ", count + 5, keys + 2) + metadata + desc
with open(sys.argv[2], "xb") as output:
    output.write(header + bytes(-len(header) % 32) + data)
