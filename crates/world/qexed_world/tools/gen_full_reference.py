#!/usr/bin/env python3
"""Generate full-worldgen reference worlds with the official 26.4.1 server.

Unlike tools/gen_reference.py (which empties biome.features and disables structures),
this script runs the official server with DEFAULT biome features and structures
enabled. It force-loads base grids in all three dimensions and also locates a
representative set of biomes and structures via `/locate` so the reference set covers
trees, ores, vegetation patches, villages, strongholds, nether fortresses/bastions,
end cities, etc.

Usage:
  python tools/gen_full_reference.py <bundler_dir> <java25_exe> <workdir> [--seed 12345] [--flat]
"""
import argparse
import glob
import json
import os
import re
import subprocess
import sys
import time

OVERWORLD_BIOMES = [
    "minecraft:plains", "minecraft:forest", "minecraft:dark_forest", "minecraft:birch_forest",
    "minecraft:cherry_grove", "minecraft:taiga", "minecraft:snowy_taiga", "minecraft:snowy_plains",
    "minecraft:desert", "minecraft:badlands", "minecraft:eroded_badlands", "minecraft:savanna",
    "minecraft:jungle", "minecraft:bamboo_jungle", "minecraft:mangrove_swamp", "minecraft:swamp",
    "minecraft:mushroom_fields", "minecraft:ice_spikes", "minecraft:meadow", "minecraft:old_growth_pine_taiga",
    "minecraft:stony_peaks", "minecraft:frozen_peaks", "minecraft:deep_dark", "minecraft:dripstone_caves",
    "minecraft:lush_caves", "minecraft:pale_garden", "minecraft:windswept_hills",
]
OVERWORLD_STRUCTURES = [
    "minecraft:village_plains", "minecraft:village_desert", "minecraft:village_savanna",
    "minecraft:village_snowy", "minecraft:village_taiga", "minecraft:desert_pyramid",
    "minecraft:jungle_pyramid", "minecraft:swamp_hut", "minecraft:igloo", "minecraft:mansion",
    "minecraft:monument", "minecraft:pillager_outpost", "minecraft:shipwreck",
    "minecraft:buried_treasure", "minecraft:ruined_portal", "minecraft:stronghold",
    "minecraft:ancient_city", "minecraft:trial_chambers", "minecraft:mineshaft",
]
NETHER_STRUCTURES = [
    "minecraft:fortress", "minecraft:bastion_remnant", "minecraft:ruined_portal",
]
END_STRUCTURES = ["minecraft:end_city"]


class ServerProc:
    def __init__(self, workdir, cp, java, props, port):
        os.makedirs(workdir, exist_ok=True)
        open(os.path.join(workdir, "eula.txt"), "w").write("eula=true\n")
        base = {
            "online-mode": "false", "level-name": "world", "spawn-protection": "0",
            "view-distance": "8", "simulation-distance": "8", "max-players": "2",
            "enable-rcon": "false", "enable-query": "false", "server-port": str(port),
            "sync-chunk-writes": "true", "pause-when-empty-seconds": "0",
            "spawn-monsters": "false", "spawn-animals": "false", "spawn-npcs": "false",
            "generate-structures": "true", "allow-cheats": "true",
        }
        base.update(props)
        with open(os.path.join(workdir, "server.properties"), "w") as f:
            for k, v in base.items():
                f.write(f"{k}={v}\n")
        self.log_path = os.path.join(workdir, "server.log")
        self.log = open(self.log_path, "w", encoding="utf-8", errors="replace")
        self.p = subprocess.Popen(
            [java, "-Xmx3G", "-cp", cp, "net.minecraft.server.Main", "--nogui"],
            cwd=workdir, stdin=subprocess.PIPE, stdout=self.log, stderr=subprocess.STDOUT, text=True,
        )
        self.pos = 0

    def wait_ready(self, timeout=300):
        t0 = time.time()
        while time.time() - t0 < timeout:
            if self.p.poll() is not None:
                raise SystemExit(f"server exited early, see {self.log_path}")
            txt = open(self.log_path, encoding="utf-8", errors="replace").read()
            if "Done (" in txt:
                time.sleep(3)
                return
            time.sleep(1)
        raise SystemExit(f"server did not start in {timeout}s, see {self.log_path}")

    def send(self, cmd):
        self.p.stdin.write(cmd + "\n")
        self.p.stdin.flush()

    def new_log_text(self):
        txt = open(self.log_path, encoding="utf-8", errors="replace").read()
        part = txt[self.pos:]
        self.pos = len(txt)
        return part

    def stop(self):
        try:
            self.send("save-all flush")
            time.sleep(5)
            self.send("stop")
            self.p.wait(timeout=120)
        except Exception:
            self.p.kill()
        self.log.close()


def parse_locate_coords(text):
    out = []
    # Matches "[123, ~, -456]" or "at 123, 64, -456"
    for m in re.finditer(r"\[(-?\d+),\s*(-?\d+|~|-?\d+\s*\([^)]+\)),\s*(-?\d+)\]", text):
        try:
            x, z = int(m.group(1)), int(m.group(3))
            out.append((x, z))
        except ValueError:
            pass
    return out


def run_world(bundler, java, workdir, seed, flat, port):
    server_jar = os.path.join(bundler, "versions", "26.4.1", "server-26.4.1.jar")
    libs = glob.glob(os.path.join(bundler, "libraries", "**", "*.jar"), recursive=True)
    cp = ";".join(libs + [server_jar])
    props = {"level-seed": str(seed)}
    if flat:
        props["level-type"] = "minecraft\\:flat"
    srv = ServerProc(workdir, cp, java, props, port)
    manifest = {"seed": seed, "flat": flat, "chunks": {}, "located": {}}
    try:
        srv.wait_ready()
        srv.new_log_text()

        if flat:
            # flat: force a 5x5 chunk grid around spawn in overworld
            srv.send("execute in minecraft:overworld run forceload add -32 -32 31 31")
            time.sleep(20)
            srv.send("execute in minecraft:overworld run forceload add 48 -32 79 15")
            time.sleep(12)
        else:
            # Base grids in all three dimensions
            srv.send("forceload add -32 -32 31 31")
            srv.send("forceload add -128 -128 -96 -96")
            srv.send("execute in minecraft:the_nether run forceload add -16 -16 31 31")
            srv.send("execute in minecraft:the_end run forceload add -32 -32 63 63")
            time.sleep(25)

            # Locate biomes and structures from spawn (0,0) via teleport-free `locate` with positions
            queries = []
            for b in OVERWORLD_BIOMES:
                queries.append(("minecraft:overworld", "biome", b))
            for s in OVERWORLD_STRUCTURES:
                queries.append(("minecraft:overworld", "structure", s))
            for s in NETHER_STRUCTURES:
                queries.append(("minecraft:the_nether", "structure", s))
            for s in END_STRUCTURES:
                queries.append(("minecraft:the_end", "structure", s))

            # Batch queries in small groups and collect positions
            found = {}
            for idx, (dim, kind, name) in enumerate(queries):
                start_pos = srv.pos
                srv.send(f"execute in {dim} run locate {kind} {name}")
                time.sleep(0.25)
                txt = open(srv.log_path, encoding="utf-8", errors="replace").read()[start_pos:]
                coords = parse_locate_coords(txt)
                if coords:
                    found[name] = [coords[0][0], coords[0][1], dim]
            # do a second pass slower for any missed ones (server main thread may still be busy)
            for idx, (dim, kind, name) in enumerate(queries):
                if name in found:
                    continue
                start_pos = srv.pos
                srv.send(f"execute in {dim} run locate {kind} {name}")
                time.sleep(0.8)
                txt = open(srv.log_path, encoding="utf-8", errors="replace").read()[start_pos:]
                coords = parse_locate_coords(txt)
                if coords:
                    found[name] = [coords[0][0], coords[0][1], dim]
            manifest["located"] = found
            print(f"located {len(found)} targets", flush=True)

            # Force-load a 3x3 chunk area around each located position
            areas = {}
            for name, (x, z, dim) in found.items():
                cx, cz = x >> 4, z >> 4
                key = (dim, max(-100000, min(100000, (cx - 1) * 16)), max(-100000, min(100000, (cz - 1) * 16)),
                       (cx + 1) * 16 + 15, (cz + 1) * 16 + 15)
                areas[key] = name
            items = list(areas.items())
            for i, ((dim, x0, z0, x1, z1), name) in enumerate(items):
                srv.send(f"execute in {dim} run forceload add {x0} {z0} {x1} {z1}")
                if (i + 1) % 8 == 0:
                    time.sleep(18)
                    print(f"forceloaded {i+1}/{len(items)} areas", flush=True)
            time.sleep(40)
            # Keep all chunks ticking to full: teleport an entity-less spectator? `forceload` already gives FULL tickets.
            srv.send("save-all flush")
            time.sleep(15)
    finally:
        srv.stop()

    json.dump(manifest, open(os.path.join(workdir, "full_manifest.json"), "w"), indent=2)
    print("DONE world:", os.path.join(workdir, "world"), flush=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("bundler")
    ap.add_argument("java")
    ap.add_argument("workdir")
    ap.add_argument("--seed", type=int, default=12345)
    ap.add_argument("--flat", action="store_true")
    ap.add_argument("--port", type=int, default=25591)
    a = ap.parse_args()
    run_world(a.bundler, a.java, a.workdir, a.seed, a.flat, a.port)


if __name__ == "__main__":
    main()
