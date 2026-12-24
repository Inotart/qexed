#!/usr/bin/env python3
"""Extract reference chunk NBT files from a vanilla 26.4.1 world into tests/reference/.

Usage:
  python tools/extract_reference.py <world_dir> <out_dir>

<world_dir> is the directory containing `dimensions/minecraft/<dim>/region/*.mca`
(e.g. <server workdir>/world). Chunks are stored as zlib-compressed NBT, the same
payload as inside the Anvil region file, plus a manifest.json describing seed/version.
"""
import json, os, struct, sys, zlib

CHUNKS = {
    "minecraft:overworld": [(-12, -12), (0, -12), (6, -2), (9, -2), (0, 0)],
    "minecraft:the_nether": [(0, 0), (3, 3), (5, 5)],
    "minecraft:the_end": [(0, 0), (5, 5), (0, 5)],
}
DIM_DIRS = {"minecraft:overworld": "overworld", "minecraft:the_nether": "the_nether", "minecraft:the_end": "the_end"}

def read_chunk_raw(region_dir, cx, cz):
    rx, rz = cx >> 5, cz >> 5
    p = os.path.join(region_dir, f"r.{rx}.{rz}.mca")
    if not os.path.exists(p):
        return None
    data = open(p, "rb").read()
    i = (cz & 31) * 32 + (cx & 31)
    off = int.from_bytes(data[i * 4:i * 4 + 3], "big")
    if not off:
        return None
    start = off * 4096
    length, comp = struct.unpack_from(">IB", data, start)
    raw = data[start + 5:start + 4 + length]
    comp &= 0x7F
    if comp == 1:
        return zlib.compress(zlib.decompress(raw, 16 + zlib.MAX_WBITS))
    if comp == 2:
        return raw
    if comp == 3:
        return zlib.compress(raw)
    raise ValueError(f"unsupported compression {comp}")

def main():
    world, out = sys.argv[1], sys.argv[2]
    manifest = {"source": "vanilla 26.4.1 server, terrain-only datapack (biome.features=[])",
                "seed": 12345, "data_version": 5141, "dimensions": {}}
    for dim, chunks in CHUNKS.items():
        d = os.path.join(out, DIM_DIRS[dim])
        os.makedirs(d, exist_ok=True)
        region_dir = os.path.join(world, "dimensions", "minecraft", DIM_DIRS[dim], "region")
        entries = []
        for cx, cz in chunks:
            raw = read_chunk_raw(region_dir, cx, cz)
            if raw is None:
                raise SystemExit(f"missing chunk {dim} ({cx},{cz})")
            fn = f"c.{cx}.{cz}.nbt.z"
            open(os.path.join(d, fn), "wb").write(raw)
            entries.append({"x": cx, "z": cz, "file": fn})
        manifest["dimensions"][dim] = entries
        print(dim, len(entries), "chunks")
    json.dump(manifest, open(os.path.join(out, "manifest.json"), "w"), indent=2)

if __name__ == "__main__":
    main()
