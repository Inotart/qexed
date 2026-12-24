#!/usr/bin/env python3
"""Compile and run a Java helper class against official server jar + libraries.

Usage:
  python tools/java_runner.py <BundledDirOrJar> <Source.java> <mainClass> [args...]

Keeps all paths in native Windows form and uses ';' classpath separators so it
works identically whether invoked from Git Bash, cmd or PowerShell.
"""
import glob
import os
import pathlib
import shutil
import subprocess
import sys


def java_bins():
    home = os.environ.get("QEXED_JAVA_HOME")
    if not home:
        jdk_dir = pathlib.Path.home() / ".jdks"
        for cand in sorted(jdk_dir.glob("openjdk-25*"), reverse=True):
            if (cand / "bin" / "javac.exe").is_file() or (cand / "bin" / "javac").is_file():
                home = str(cand)
                break
    if not home:
        home = os.environ.get("JAVA_HOME")
    if not home:
        java_path = shutil.which("java")
        javac_path = shutil.which("javac")
        if java_path and javac_path:
            return java_path, javac_path
        raise SystemExit("set QEXED_JAVA_HOME or JAVA_HOME, or put java/javac on PATH")
    java = str(pathlib.Path(home) / "bin" / ("java.exe" if os.name == "nt" else "java"))
    javac = str(pathlib.Path(home) / "bin" / ("javac.exe" if os.name == "nt" else "javac"))
    return java, javac


def classpath_for(jar_or_bundler):
    p = pathlib.Path(jar_or_bundler).resolve()
    if p.is_dir():
        candidates = list(p.rglob("server-26.4.1.jar")) + list(p.rglob("server.jar"))
        if not candidates:
            raise SystemExit(f"no server jar under {p}")
        jar = candidates[0]
        lib_root = p / "libraries"
    else:
        jar = p
        lib_root = None
        for parent in p.parents:
            if (parent / "libraries").is_dir():
                lib_root = parent / "libraries"
                break
            if parent.name == "versions":
                candidate = parent.parent / "libraries"
                if candidate.is_dir():
                    lib_root = candidate
                    break
    libs = sorted(glob.glob(str(lib_root / "**" / "*.jar"), recursive=True)) if lib_root else []
    return [str(jar), *libs]


def main():
    if len(sys.argv) < 4:
        raise SystemExit("usage: java_runner.py <jar_or_bundler> <Source.java> <mainClass> [args...]")
    jar_or_bundler, source, main_class = sys.argv[1], sys.argv[2], sys.argv[3]
    prog_args = sys.argv[4:]
    cp = classpath_for(jar_or_bundler)
    java, javac = java_bins()
    out = pathlib.Path.home() / "AppData" / "Local" / "Temp" / ("qexed_java_" + pathlib.Path(main_class).name)
    out.mkdir(parents=True, exist_ok=True)
    cp_compile = os.pathsep.join(cp)
    subprocess.run([javac, "-encoding", "UTF-8", "-cp", cp_compile, "-d", str(out), str(pathlib.Path(source).resolve())], check=True)
    cp_run = os.pathsep.join([str(out), *cp])
    r = subprocess.run([java, "-Xmx3G", "-cp", cp_run, main_class, *prog_args])
    sys.exit(r.returncode)


if __name__ == "__main__":
    main()
