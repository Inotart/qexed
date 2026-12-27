#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")" && pwd)"
src="$root/src/java"
out="$root/build/classes"
if [[ -n "${JAVA_HOME:-}" && -x "$JAVA_HOME/bin/javac" ]]; then
  javac_bin="$JAVA_HOME/bin/javac"
elif command -v javac >/dev/null 2>&1; then
  javac_bin="$(command -v javac)"
else
  echo "SKIP: javac not found (JDK unavailable)" >&2
  exit 0
fi
mkdir -p "$out"
mapfile -t files < <(find "$src" -name '*.java' -type f | sort)
if [[ ${#files[@]} -eq 0 ]]; then echo "no Java sources under $src" >&2; exit 1; fi
"$javac_bin" -encoding UTF-8 -d "$out" "${files[@]}"
echo "compiled ${#files[@]} bridge sources -> $out"
