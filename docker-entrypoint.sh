#!/usr/bin/env bash
set -euo pipefail

# 宿主挂载的 /data 可能属于 root：以 root 启动容器时只修正顶层目录属主，
# 再通过 gosu 降到 qexed 用户执行服务端（避免对大存档目录递归 chown）。
if [ "$(id -u)" = "0" ]; then
  chown qexed:qexed /data 2>/dev/null || true
  exec gosu qexed "$@"
fi

exec "$@"
