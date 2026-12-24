#!/usr/bin/env python3
"""Generate the terrain-only reference world with the official 26.4.1 server.

Usage:
  python tools/gen_reference.py <mc2641_dir> <java25_exe> <workdir> [seed]

<mc2641_dir> is the directory produced by the official server bundler: it must contain
`versions/26.4.1/server-26.4.1.jar` and `libraries/**/*.jar`.
A datapack that only empties every biome's `features` list is installed so the vanilla
server writes pure terrain (noise + material rules + carvers + aquifer) without features.
"""
import glob, json, os, shutil, subprocess, sys, time, zipfile

CHUNK_CMDS = [
    "forceload add 0 0 191 191",
    "forceload add -160 -160 -1 -1",
    "execute in minecraft:the_nether run forceload add 0 0 127 127",
    "execute in minecraft:the_end run forceload add 0 0 127 127",
]

def build_datapack(jar, out):
    z = zipfile.ZipFile(jar)
    biome_dir = os.path.join(out, "data", "minecraft", "worldgen", "biome")
    os.makedirs(biome_dir, exist_ok=True)
    for name in z.namelist():
        if name.startswith("data/minecraft/worldgen/biome/") and name.endswith(".json"):
            d = json.loads(z.read(name))
            d["features"] = []
            json.dump(d, open(os.path.join(biome_dir, os.path.basename(name)), "w"))
    json.dump({"pack": {"description": "terrain only (no features)", "min_format": 129, "max_format": 129}},
              open(os.path.join(out, "pack.mcmeta"), "w"))

def main():
    mc, java, workdir = sys.argv[1], sys.argv[2], sys.argv[3]
    seed = sys.argv[4] if len(sys.argv) > 4 else "12345"
    server_jar = os.path.join(mc, "versions", "26.4.1", "server-26.4.1.jar")
    libs = glob.glob(os.path.join(mc, "libraries", "**", "*.jar"), recursive=True)
    cp = ";".join(libs + [server_jar])
    os.makedirs(workdir, exist_ok=True)
    dp = os.path.join(workdir, "_dp_terrain_only")
    build_datapack(server_jar, dp)
    world = os.path.join(workdir, "world")
    dpdir = os.path.join(world, "datapacks")
    os.makedirs(dpdir, exist_ok=True)
    shutil.copytree(dp, os.path.join(dpdir, "terrain_only"), dirs_exist_ok=True)
    open(os.path.join(workdir, "eula.txt"), "w").write("eula=true\n")
    props = {"level-seed": seed, "online-mode": "false", "level-name": "world", "spawn-protection": "0",
             "view-distance": "6", "simulation-distance": "6", "max-players": "1", "enable-rcon": "false",
             "enable-query": "false", "server-port": "25599", "sync-chunk-writes": "true",
             "pause-when-empty-seconds": "0", "generate-structures": "false"}
    with open(os.path.join(workdir, "server.properties"), "w") as f:
        for k, v in props.items():
            f.write(f"{k}={v}\n")
    log_path = os.path.join(workdir, "server.log")
    log = open(log_path, "w", encoding="utf-8", errors="replace")
    p = subprocess.Popen([java, "-Xmx2G", "-cp", cp, "net.minecraft.server.Main", "--nogui"],
                         cwd=workdir, stdin=subprocess.PIPE, stdout=log, stderr=subprocess.STDOUT, text=True)
    t0 = time.time()
    while time.time() - t0 < 240:
        time.sleep(1)
        if p.poll() is not None:
            break
        if "Done (" in open(log_path, encoding="utf-8", errors="replace").read():
            break
    else:
        p.kill(); raise SystemExit("server did not start")
    for c in CHUNK_CMDS:
        p.stdin.write(c + "\n"); p.stdin.flush(); time.sleep(8)
    for c in ("save-all flush", "stop"):
        p.stdin.write(c + "\n"); p.stdin.flush(); time.sleep(2)
    p.wait(timeout=120)
    log.close()
    print("world written to", world)

if __name__ == "__main__":
    main()
