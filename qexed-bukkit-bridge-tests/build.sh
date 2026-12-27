#!/usr/bin/env bash
set -euo pipefail
root="$(cd "$(dirname "$0")" && pwd)"
bridge_classes="$root/../plugins/bukkit-bridge/build/classes"
if [[ ! -f "$bridge_classes/qexed/bridge/Main.class" ]]; then
  echo "bridge classes missing at $bridge_classes; run plugins/bukkit-bridge/build.sh first" >&2
  exit 1
fi
if [[ -n "${JAVA_HOME:-}" && -x "$JAVA_HOME/bin/javac" ]]; then
  javac_bin="$JAVA_HOME/bin/javac"; jar_bin="$JAVA_HOME/bin/jar"
else
  javac_bin="$(command -v javac)"; jar_bin="$(command -v jar)"
fi

build_one() {
  local name="$1" source="$2"
  local stage="$root/build/$name"
  rm -rf "$stage"; mkdir -p "$stage"
  cp "$root/plugins/$name/plugin.yml" "$stage/plugin.yml"
  "$javac_bin" -encoding UTF-8 -cp "$bridge_classes" -d "$stage" "$root/$source"
  "$jar_bin" --create --file "$root/plugins/$name.jar" -C "$stage" .
  echo "built $root/plugins/$name.jar"
}

build_one T3SmokePlugin 'src/qexed/test/smoke/SmokePlugin.java'
build_one T3EventPlugin 'src/qexed/test/event/EventPlugin.java'
build_one T3ChatFilterPlugin 'src/qexed/test/chat/ChatFilterPlugin.java'
