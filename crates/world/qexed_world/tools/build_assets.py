#!/usr/bin/env python3
"""Rebuild assets/vanilla from an official Minecraft 26.4.1 server jar + reports.

Usage:
  python tools/build_assets.py <server-26.4.1.jar> <reports/blocks.json> <out_assets_dir> [<libraries_dir>]

Extracts the official data pack JSON, compacts reports/blocks.json, then runs
`ExportBiomeParams.java` against the official jar to export bootstrap-generated
multi-noise biome parameter lists. JDK 25 and the version's libraries are required.
"""
import json, os, pathlib, shutil, subprocess, sys, tempfile, zipfile


def find_libraries(jar, supplied=None):
    if supplied:
        root = pathlib.Path(supplied)
        if root.is_dir():
            return root
        raise SystemExit(f"libraries directory does not exist: {root}")
    for parent in pathlib.Path(jar).resolve().parents:
        candidate = parent / "libraries"
        if candidate.is_dir():
            return candidate
    raise SystemExit("could not locate libraries/; pass it as the fourth argument")


def java_tools():
    suffix = ".exe" if os.name == "nt" else ""
    home = os.environ.get("JAVA_HOME")
    java = os.environ.get("JAVA")
    javac = os.environ.get("JAVAC")
    if home:
        bin_dir = pathlib.Path(home) / "bin"
        if not java and (bin_dir / f"java{suffix}").is_file():
            java = str(bin_dir / f"java{suffix}")
        if not javac and (bin_dir / f"javac{suffix}").is_file():
            javac = str(bin_dir / f"javac{suffix}")
    if not javac:
        javac = shutil.which("javac") or "javac"
    if not java:
        sibling = pathlib.Path(javac).with_name(f"java{suffix}")
        java = str(sibling) if sibling.is_file() else (shutil.which("java") or "java")
    return java, javac


def export_biome_parameters(jar, libraries, out):
    script_dir = pathlib.Path(__file__).resolve().parent
    source = script_dir / "ExportBiomeParams.java"
    java, javac = java_tools()
    jars = [str(p) for p in pathlib.Path(libraries).rglob("*.jar")]
    classpath = os.pathsep.join([str(jar), *jars])
    target = pathlib.Path(out) / "data" / "minecraft" / "worldgen" / "multi_noise_biome_source_parameter_list"
    target.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="qexed-world-biomes-") as tmp:
        subprocess.run([javac, "-cp", classpath, "-d", tmp, str(source)], check=True)
        runtime_classpath = os.pathsep.join([classpath, tmp])
        subprocess.run([java, "-cp", runtime_classpath, "ExportBiomeParams", str(target)], check=True)

def main():
    if len(sys.argv) not in (4, 5):
        raise SystemExit("usage: build_assets.py <server-26.4.1.jar> <reports/blocks.json> <out_assets_dir> [<libraries_dir>]")
    jar, blocks_json, out = sys.argv[1], sys.argv[2], sys.argv[3]
    libraries = find_libraries(jar, sys.argv[4] if len(sys.argv) == 5 else None)
    os.makedirs(out, exist_ok=True)
    z = zipfile.ZipFile(jar)
    prefixes = ("data/minecraft/worldgen/", "data/minecraft/tags/worldgen/",
                "data/minecraft/tags/block/", "data/minecraft/tags/fluid/",
                "data/minecraft/dimension_type/", "data/minecraft/structure/")
    n = 0
    for info in z.infolist():
        if info.filename.startswith(prefixes) and not info.is_dir():
            z.extract(info, out)
            n += 1
    b = json.load(open(blocks_json))
    out_blocks = {"source": "minecraft 26.4.1 reports/blocks.json", "blocks": {}, "max_state_id": 0}
    for name, blk in sorted(b.items()):
        states, default = [], None
        for st in blk.get("states", []):
            sid = st["id"]
            out_blocks["max_state_id"] = max(out_blocks["max_state_id"], sid)
            props = st.get("properties", {})
            if st.get("default"):
                default = sid
            states.append([sid, props] if props else [sid])
        if default is None and states:
            default = states[0][0]
        out_blocks["blocks"][name] = {"default": default, "properties": blk.get("properties", {}), "states": states}
    os.makedirs(os.path.join(out, "reports"), exist_ok=True)
    json.dump(out_blocks, open(os.path.join(out, "reports", "block_states.json"), "w", encoding="utf-8"), separators=(",", ":"))
    export_biome_parameters(jar, libraries, out)
    print(f"extracted {n} json files, {len(out_blocks['blocks'])} blocks, max_state_id={out_blocks['max_state_id']}")

if __name__ == "__main__":
    main()
