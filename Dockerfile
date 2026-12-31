# syntax=docker/dockerfile:1

# 多阶段构建：仅把 release 二进制与运行所需最小环境打入最终镜像。
# rust:1.98.1-bookworm 已内置 build-essential / pkg-config / ca-certificates
FROM rust:1.98.1-bookworm AS builder

WORKDIR /src
COPY . .

RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p qexed_server \
    && cp /src/target/release/qexed_server /usr/local/bin/qexed_server

FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates gosu \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 1000 qexed \
    && useradd --system --uid 1000 --gid qexed --create-home --home-dir /data qexed

COPY --from=builder /usr/local/bin/qexed_server /usr/local/bin/qexed_server
COPY docker-entrypoint.sh /usr/local/bin/docker-entrypoint.sh
RUN chmod +x /usr/local/bin/docker-entrypoint.sh

# QEXED_ROOT 指向 /data：server.properties / config / plugins / 存档均在此目录，
# 通过 -v <host-dir>:/data 持久化；QEXED_* 环境变量可覆盖全部服务配置。
ENV QEXED_ROOT=/data \
    QEXED_BIND=0.0.0.0:25565

WORKDIR /data
VOLUME ["/data"]

# Minecraft 默认 TCP/UDP 端口与 Source RCON 默认端口
EXPOSE 25565/tcp 25565/udp 25575/tcp

# 以 root 进入 entrypoint 修正挂载目录权限后降权到 qexed 执行服务端
ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]
CMD ["/usr/local/bin/qexed_server"]
