# Minecraft 1.7.2–1.14.3 网络栈 Yarn 映射规格

> 用途：为编写纯反射的无头原版客户端驱动 `HeadlessVanillaClientCommunity.java` 提供权威类名、方法/字段名与描述符、代际断点。
> 本文所有 **named 全限定名、方法名、字段名、描述符** 均逐字来自 Tiny v1 映射文件；标注「字节码实测」的 handler 名称、包 ID、协议号来自对应版本客户端 jar 的 classfile 常量池/`<init>` 与枚举子类构造器，非记忆推测。

## A. 数据源与解析约定

| 版本段 | 映射源 | Yarn 版本 | 备注 |
|---|---|---|---|
| 1.7.2、1.7.10、1.8、1.8.9、1.9.4、1.10.2、1.11.2、1.12.2、1.13.2 | Legacy Fabric Yarn `+build.604` | `1.7.2+build.604` … `1.13.2+build.604` | 统一 intermediary ID：`class_1957`=ClientConnection、`class_1962`=NetworkState、`class_2569`=NetworkSide、`class_826`=NetworkEncryptionUtils、`class_901`=SharedConstants、`class_1541`=Bootstrap、`class_1982`=Text、`class_1600`=MinecraftClient |
| 1.14.3 | Fabric Yarn `1.14.3+build.13` | `1.14.3+build.13` | 独立 intermediary ID，且 named 包布局特殊（见 §B） |
| 1.14.4（对照） | Fabric Yarn `1.14.4+build.18` | `1.14.4+build.18` | 与 1.14.3 共享 intermediary ID，但 named 包布局不同 |

Tiny v1 首行：`v1	official	intermediary	named`；行格式 `CLASS obf inter named` / `METHOD owner obfDesc obfName interName namedName` / `FIELD owner obfDesc obfName interName namedName`。**Tiny 中不含 `<init>` 条目**，构造器签名由客户端 jar 的 classfile 读取后，用同版本 `obf→named` 类表翻译描述符得到。

反射强制约定：
1. **类定位**用 intermediary（`net/minecraft/class_XXXX`）或 named，二者在映射版本内一一对应；1.14.3 与 1.14.4 的 intermediary ID 一致，但 named 包名不同，跨版本共用驱动时必须按映射版本选择 named。
2. **成员定位**用 named 方法/字段名 + **named 描述符**。多个 obf 方法在 Tiny 中同名（如 `a`）且实现类中大量方法未映射（`method_xxxxx`），仅靠 named 名可能命中错误重载；描述符是最可靠签名。
3. 枚举常量名 `HANDSHAKING`、`PLAY`、`STATUS`、`LOGIN` 是 classfile 中的字符串常量，**全代际未混淆**，`NetworkState.valueOf("HANDSHAKING")` 可用；1.14.3/1.14.4 枚举字段名未映射（`field_11688`–`field_11691`）。

## B. 核心类命名断点

| named 类 | 1.7.2–1.13.2（Legacy Yarn） | 1.14.3（Fabric Yarn build.13） | 1.14.4（对照） |
|---|---|---|---|
| 连接 | `net/minecraft/network/ClientConnection` (`class_1957`) | 同名 (`class_2535`) | 同名 (`class_2535`) |
| 状态 | `net/minecraft/network/NetworkState` (`class_1962`) | 同名 (`class_2539`) | 同名 (`class_2539`) |
| 方向 | `net/minecraft/network/NetworkSide` (`class_2569`) | 同名 (`class_2598`) | 同名 (`class_2598`) |
| 包基类 | `net/minecraft/network/Packet` | 同名 | 同名 |
| 监听器 | `net/minecraft/network/listener/*PacketListener` | 同名 | 同名 |
| 握手/查询/登录/游戏包 | `net/minecraft/network/packet/{c2s,s2c}/{handshake,query,login,play}/*` | **拆分为** `net/minecraft/server/network/packet/*C2SPacket` 与 `net/minecraft/client/network/packet/*S2CPacket`（扁平，无状态子包） | 改回 `net/minecraft/network/packet/{c2s,s2c}/{handshake,query,login,play}/*` |
| 加密工具 | `net/minecraft/network/NetworkEncryptionUtils` (`class_826`) | 同名 (`class_3515`) | 同名 (`class_3515`) |
| 共享常量 | `net/minecraft/util/SharedConstants` (`class_901`) | `net/minecraft/SharedConstants` (`class_155`) | 同名 |
| 引导 | `net/minecraft/Bootstrap` (`class_1541`) | 同名 (`class_2966`) | 同名 |
| 文本 | `net/minecraft/text/Text` (`class_1982`) | 同名 (`class_2561`) | 同名 |
| 客户端 | `net/minecraft/client/MinecraftClient` (`class_1600`) | 同名 (`class_310`) | 同名 |
| 登录/游戏处理器 | `net/minecraft/client/network/ClientLoginNetworkHandler` (`class_1843`)、`ClientPlayNetworkHandler` (`class_1845`) | 同名 (`class_635`、`class_634`) | 同名 |

其他常量 intermediary 对照（Legacy → 1.14.3）：
- `PacketEncryptionManager` `class_1954`→`class_2524`；`PacketDecryptor` `class_1955`→`class_2528`；`PacketEncryptor` `class_1956`→`class_2529`。
- `ClientQueryPacketListener` `class_2078`→`class_2921`；`ClientLoginPacketListener` `class_2073`→`class_2896`；`ClientPlayPacketListener` `class_1993`→`class_2602`。
- `Texts` `class_2293`（Legacy，1.7.x 无）→ 1.14.3 未映射到同名（1.14.4 为 `class_341`）。

## C. `net/minecraft/network/ClientConnection`

### 稳定字段（全代际）

| named 字段 | named 描述符 | 说明 |
|---|---|---|
| `channel` | `Lio/netty/channel/Channel;` | Netty 通道 |
| `packetListener` | `Lnet/minecraft/network/listener/PacketListener;` | 当前监听器 |
| `packetQueue` | `Ljava/util/Queue;` | 待发队列 |
| `address` | `Ljava/net/SocketAddress;` | 远端地址 |
| `disconnectReason` | `Lnet/minecraft/text/Text;` | 断连原因 |
| `ATTR_KEY_PROTOCOL` | `Lio/netty/util/AttributeKey;` | 1.8+ 保存 `NetworkState` 的 channel attribute；1.7.x 亦有此字段但另有 `state` 字段 |

其他字段：`isClient:Z`（1.7.x）、`state:Lnet/minecraft/network/NetworkState;`（**仅 1.7.x**）、`encrypted:Z`、`side:Lnet/minecraft/network/NetworkSide;`（1.8+）、`disconnected:Z`（1.8+）、`LOGGER`/`MARKER_NETWORK`/`MARKER_NETWORK_PACKETS`、`CLIENT_IO_GROUP*`（1.14.3+）。

### 稳定方法

| named 方法 | named 描述符 | 备注 |
|---|---|---|
| `setState` | `(Lnet/minecraft/network/NetworkState;)V` | 全代际 |
| `setPacketListener` | `(Lnet/minecraft/network/listener/PacketListener;)V` | 全代际 |
| `getPacketListener` | `()Lnet/minecraft/network/listener/PacketListener;` | 全代际 |
| `getDisconnectReason` | `()Lnet/minecraft/text/Text;` | 全代际 |
| `disconnect` | `(Lnet/minecraft/text/Text;)V` | 全代际 |
| `setupEncryption` | `(Ljavax/crypto/SecretKey;)V` | 全代际（AES-CFB8 密钥） |
| `tick` / `sendQueuedPackets` / `disableAutoRead` / `isOpen` / `isLocal` / `isEncrypted` / `hasChannel` | `()V` / `()Z` | `isEncrypted`/`hasChannel` 自 1.8 起有命名 |
| `getAddress` | `()Ljava/net/SocketAddress;` | 全代际 |
| `send` | `(Lnet/minecraft/network/Packet;)V` | 1.8–1.14.4 |
| `channelRead0` | `(Lio/netty/channel/ChannelHandlerContext;Lnet/minecraft/network/Packet;)V` | 全代际 |

### 关键断点（按版本）

| 能力 | 1.7.2 / 1.7.10 | 1.8 | 1.8.9–1.13.2 | 1.14.3 | 1.14.4 |
|---|---|---|---|---|---|
| 连接远程 | `connect (Ljava/net/InetAddress;I)Lnet/minecraft/network/ClientConnection;` | `method_10590 (Ljava/net/InetAddress;I)Lnet/minecraft/network/ClientConnection;` | `connect (Ljava/net/InetAddress;IZ)Lnet/minecraft/network/ClientConnection;` | `connect (Ljava/net/InetAddress;IZ)Lnet/minecraft/network/ClientConnection;` | 同左 |
| 本地连接 | `connectLocal (Ljava/net/SocketAddress;)Lnet/minecraft/network/ClientConnection;` | 同左 | 同左 | **`connect (Ljava/net/SocketAddress;)Lnet/minecraft/network/ClientConnection;`**（对应 1.14.4 `connectLocal`，intermediary `method_10769`） | `connectLocal (Ljava/net/SocketAddress;)Lnet/minecraft/network/ClientConnection;` |
| 发送带回调 | `send (Lnet/minecraft/network/Packet;[Lio/netty/util/concurrent/GenericFutureListener;)V`；`sendImmediately` 同签名 | `send (Lnet/minecraft/network/Packet;Lio/netty/util/concurrent/GenericFutureListener;[Lio/netty/util/concurrent/GenericFutureListener;)V`；`sendImmediately (Lnet/minecraft/network/Packet;[Lio/netty/util/concurrent/GenericFutureListener;)V` | 1.8.9–1.12.2 同 1.8；1.13.2 仅 `send (Lnet/minecraft/network/Packet;)V` + `method_20160`/`method_20161 (Lnet/minecraft/network/Packet;Lio/netty/util/concurrent/GenericFutureListener;)V` | `send (Lnet/minecraft/network/Packet;Lio/netty/util/concurrent/GenericFutureListener;)V`；`sendImmediately (Lnet/minecraft/network/Packet;Lio/netty/util/concurrent/GenericFutureListener;)V` | 同左 |
| 压缩阈值 | **无** | `setCompressionThreshold (I)V`（1.8 起） | `setCompressionThreshold (I)V` | **`setMinCompressedSize (I)V`**（intermediary `method_10760`） | `setCompressionThreshold (I)V` |
| 状态读取 | 字段 `state` | `channel.attr(ATTR_KEY_PROTOCOL)` | 同左 | 同左 | 同左 |

1.14.3 另有 `handlePacket (Lnet/minecraft/network/Packet;Lnet/minecraft/network/listener/PacketListener;)V`；1.14.4 改为 `channelRead0 (Lio/netty/channel/ChannelHandlerContext;Lnet/minecraft/network/Packet;)V`。

## D. `NetworkState` / `NetworkSide` 与包注册表

### NetworkSide

- 1.8–1.13.2：`net/minecraft/network/NetworkSide`，枚举常量 `SERVERBOUND` (`a`)、`CLIENTBOUND` (`b`)、`field_11579` (`[Lnet/minecraft/network/NetworkSide;`)。
- 1.14.3/1.14.4：`field_11941` (`a`，SERVERBOUND)、`field_11942` (`b`，CLIENTBOUND)、`field_11940`；常量名未映射。

### NetworkState 注册表断点

| 版本 | 注册表字段 | 注册 / 查询方法（named 描述符） |
|---|---|---|
| 1.7.2, 1.7.10 | `CLIENT_TO_SERVER:Lcom/google/common/collect/BiMap;`、`SERVER_TO_CLIENT:Lcom/google/common/collect/BiMap;`、`stateId:I`、`TYPE:Lgnu/trove/map/TIntObjectMap;`、`PACKET_TO_STATE:Ljava/util/Map;` | `registerClientToServer (ILjava/lang/Class;)Lnet/minecraft/network/NetworkState;`、`registerServerToClient (ILjava/lang/Class;)Lnet/minecraft/network/NetworkState;`、`getClientToServer ()Lcom/google/common/collect/BiMap;`、`getServerToClient ()Lcom/google/common/collect/BiMap;`、`getReceivablePackets (Z)Lcom/google/common/collect/BiMap;`、`getSendablePackets (Z)Lcom/google/common/collect/BiMap;`、`getId ()I`、`byId (I)Lnet/minecraft/network/NetworkState;` |
| 1.8–1.13.2 | `packetClasses:Ljava/util/Map;`、`PACKET_TO_STATE:Ljava/util/Map;`、`stateId:I` | `register (Lnet/minecraft/network/NetworkSide;Ljava/lang/Class;)Lnet/minecraft/network/NetworkState;`、`getRawId (Lnet/minecraft/network/NetworkSide;Lnet/minecraft/network/Packet;)Ljava/lang/Integer;`、`createPacket (Lnet/minecraft/network/NetworkSide;I)Lnet/minecraft/network/Packet;`、`getId ()I`、`byId (I)Lnet/minecraft/network/NetworkState;` |
| 1.14.3, 1.14.4 | `packetHandlerMap:Ljava/util/Map;`、`HANDLER_STATE_MAP:Ljava/util/Map;`、`id:I`、`STATES:[Lnet/minecraft/network/NetworkState;` | `addPacket (Lnet/minecraft/network/NetworkSide;Ljava/lang/Class;)Lnet/minecraft/network/NetworkState;`、`getPacketHandler (Lnet/minecraft/network/NetworkSide;I)Lnet/minecraft/network/Packet;`、`getPacketId (Lnet/minecraft/network/NetworkSide;Lnet/minecraft/network/Packet;)Ljava/lang/Integer;`、`getId ()I`、`byId (I)Lnet/minecraft/network/NetworkState;` |

全代际枚举字段：`HANDSHAKING`、`PLAY`、`STATUS`、`LOGIN`（1.14.3/1.14.4 字段名未映射为枚举常量名，但 `valueOf` 可用）；`values ()[Lnet/minecraft/network/NetworkState;`、`byId (I)`。
1.7.x 注册由显式包 ID 写入 BiMap；1.8+ 注册按 `(状态, 方向)` 各自从 0 顺序递增，驱动无需硬编码整表，可用 `getRawId`/`getPacketId` 或 `createPacket`/`getPacketHandler` 查询。

## E. 监听器接口回调

所有方法名与参数类型均来自 Tiny；参数包路径在 1.14.3 与 1.14.4 不同（§B）。

- `net/minecraft/network/listener/PacketListener`：`onDisconnected (Lnet/minecraft/text/Text;)V` 全代际；1.7.x 另有 `switchNetworkState (Lnet/minecraft/network/NetworkState;Lnet/minecraft/network/NetworkState;)V`、`tick ()V`；1.14.4 增 `getConnection ()Lnet/minecraft/network/ClientConnection;`。
- `ClientQueryPacketListener`：全代际 `onResponse (L.../QueryResponseS2CPacket;)V`、`onPong (L.../QueryPongS2CPacket;)V`。
- `ClientLoginPacketListener`：
  - 1.7.x：`onHello (L.../LoginHelloS2CPacket;)V`、`onLoginSuccess (L.../LoginSuccessS2CPacket;)V`、`onDisconnect (L.../LoginDisconnectS2CPacket;)V`。
  - 1.8–1.12.2：增 `onCompression (L.../LoginCompressionS2CPacket;)V`。
  - 1.13.2：再增 `method_20383 (Lnet/minecraft/class_4394;)V`。
  - 1.14.3/1.14.4：`onHello`、`onCompression`、`onLoginSuccess`、`onDisconnect`、`onQueryRequest (L.../LoginQueryRequestS2CPacket;)V`（无 `method_20383`）。
- `ClientPlayPacketListener`：关键回调全代际同名 `onGameJoin (L.../GameJoinS2CPacket;)V`、`onDisconnect (L.../DisconnectS2CPacket;)V`、`onKeepAlive (L.../KeepAliveS2CPacket;)V`、`onCustomPayload (L.../CustomPayloadS2CPacket;)V`、`onPlayerPositionLook (L.../PlayerPositionLookS2CPacket;)V`、`onChatMessage (L.../ChatMessageS2CPacket;)V`；1.7.10+ 陆续增加大量方法。**注意**：Tiny 中该接口多数方法的 obf 名为 `a`，反射必须按 named 名 + 描述符定位接口方法；实现类 (`ClientPlayNetworkHandler` 等) 的对应方法多为 `method_xxxxx` 未映射，用 `Proxy` 实现接口或反射调用接口默认分派最稳。

## F. 关键包类与 `<init>` 构造签名

下表优先列出非默认构造器（`<init> ()V` 省略）。 named 名在 1.14.3 的包路径见 §B；1.7.2–1.13.2 路径统一为 `net/minecraft/network/packet/{c2s,s2c}/<state>/<SimpleName>`，1.14.4 相同。

### 握手 / 查询 / 登录（构造签名全代际高度一致）

| 类名 | `<init>` 描述符（1.7.2 → 1.14.4） | 字段（1.7.2 示例，其余版本同名字段） |
|---|---|---|
| `HandshakeC2SPacket` | 1.7.2–1.11.2 `(ILjava/lang/String;ILnet/minecraft/network/NetworkState;)V`；**1.12.2–1.14.4 `(Ljava/lang/String;ILnet/minecraft/network/NetworkState;)V`**（去掉协议版本参数，协议号写入字段 `protocolVersion`） | 1.7.2：`protocolVersion:I`、`address:Ljava/lang/String;`、`port:I`、`state:Lnet/minecraft/network/NetworkState;` |
| `QueryRequestC2SPacket` | 仅默认构造 `<init> ()V` | — |
| `QueryPingC2SPacket` | `(J)V` | `startTime:J` |
| `QueryPongS2CPacket` | `(J)V` | `startTime:J` |
| `QueryResponseS2CPacket` | `(Lnet/minecraft/server/ServerMetadata;)V`（1.14.3/1.14.4 同） | `metadata:Lnet/minecraft/server/ServerMetadata;` |
| `LoginHelloC2SPacket` | `(Lcom/mojang/authlib/GameProfile;)V` | `profile:Lcom/mojang/authlib/GameProfile;` |
| `LoginHelloS2CPacket` | `(Ljava/lang/String;Ljava/security/PublicKey;[B)V` | `serverId:Ljava/lang/String;`、`publicKey:Ljava/security/PublicKey;`、`nonce:[B` |
| `LoginKeyC2SPacket` | `(Ljavax/crypto/SecretKey;Ljava/security/PublicKey;[B)V` | `encryptedSecretKey:[B`、`encryptedNonce:[B` |
| `LoginCompressionS2CPacket` | `(I)V`（**1.7.x 无此类**） | `compressionThreshold:I` |
| `LoginSuccessS2CPacket` | `(Lcom/mojang/authlib/GameProfile;)V` | `profile:Lcom/mojang/authlib/GameProfile;` |
| `LoginDisconnectS2CPacket` | `(Lnet/minecraft/text/Text;)V` | `reason:Lnet/minecraft/text/Text;` |
| `LoginQueryRequestS2CPacket` | 1.14.3/1.14.4 新增；字段 `queryId:I`、`channel:Lnet/minecraft/util/Identifier;`、`payload:Lnet/minecraft/util/PacketByteBuf;` | — |

### 游戏态关键包（构造断点）

| 类名 | 1.7.2–1.7.10 | 1.8 | 1.9.4–1.12.2 | 1.13.2 | 1.14.3 / 1.14.4 |
|---|---|---|---|---|---|
| `GameJoinS2CPacket` | `(ILnet/minecraft/world/GameMode;ZILnet/minecraft/world/Difficulty;ILnet/minecraft/world/level/LevelGeneratorType;)V` | 尾部增 `Z` | 同 1.8（1.9.4 第 2 参为 `Lnet/minecraft/world/level/LevelInfo$GameMode;`） | `(ILnet/minecraft/class_3593;ZILnet/minecraft/class_2960;ILnet/minecraft/world/IWorld;Z)V` | `(ILnet/minecraft/world/GameMode;ZLnet/minecraft/world/dimension/DimensionType;ILnet/minecraft/world/level/LevelGeneratorType;IZ)V` |
| `KeepAliveS2CPacket` | `(I)V` | `(I)V` | `(I)V`（1.12.2 起改 `(J)V`） | `(J)V` | `(J)V` |
| `DisconnectS2CPacket` | `(Lnet/minecraft/text/Text;)V` | 同 | 同 | 同 | 同 |
| `CustomPayloadC2SPacket` / `CustomPayloadS2CPacket` | `(Ljava/lang/String;Lio/netty/buffer/ByteBuf;)V` \| `(Ljava/lang/String;[B)V` | `(Ljava/lang/String;Lnet/minecraft/util/PacketByteBuf;)V` | 同 1.8 | **`(Lnet/minecraft/util/Identifier;Lnet/minecraft/util/PacketByteBuf;)V`** | 同 1.13.2 |
| `PlayerMoveC2SPacket` | `(Z)V` | `(Z)V` | `(Z)V` | `(Z)V` | `(Z)V` |
| `ClientSettingsC2SPacket` | `(Ljava/lang/String;ILnet/minecraft/client/gui/hud/ChatVisibility;ZLnet/minecraft/world/Difficulty;Z)V` | `(Ljava/lang/String;ILnet/minecraft/client/gui/hud/ChatVisibility;ZI)V` | `(Ljava/lang/String;ILnet/minecraft/entity/player/PlayerEntity$ChatVisibilityType;ZILnet/minecraft/client/gui/screen/options/HandOption;)V` | `(Ljava/lang/String;ILaoc$b;ZILnet/minecraft/entity/EquipmentSlot;)V` | `(Ljava/lang/String;ILnet/minecraft/client/options/ChatVisibility;ZILnet/minecraft/util/Arm;)V` |
| `ClientStatusC2SPacket` | `(Lnet/minecraft/class_2055;)V` | `(Lnet/minecraft/class_2055;)V` | `(Lnet/minecraft/network/packet/c2s/play/ClientStatusC2SPacket$Mode;)V` | 同 1.9.4 | 1.14.3 `(Lnz$a;)V`；1.14.4 `(Lnet/minecraft/network/packet/c2s/play/ClientStatusC2SPacket$Mode;)V` |

`ServerMetadata` 关键字段：`description:Lnet/minecraft/text/Text;`、`favicon:Ljava/lang/String;`（全代际），1.13.2+ 增 `players:Lnet/minecraft/server/ServerMetadata$Players;`、`version:Lnet/minecraft/server/ServerMetadata$Version;`（1.7.x–1.12.2 对应 `field_8848:Lnet/minecraft/class_2082;`、`field_8849:Lnet/minecraft/class_2085;`）；getter `getDescription`、`getFavicon` 全代际，`getPlayers`/`getVersion` 自 1.13.2。

## G. 关键包 ID（字节码实测：客户端 `NetworkState` 枚举子类构造器）

下表从各版本客户端 jar 的 `NetworkState$*` / 枚举子类 `<init>` 中实际注册序列重建；1.8+ 各 `(状态, 方向)` 独立从 0 递增。列出驱动最常接触的包。

| 状态 | 方向 | 包类 | 1.7.2 / 1.7.10 | 1.8 | 1.9.4–1.13.2 | 1.14.3 / 1.14.4 |
|---|---|---|---|---|---|---|
| HANDSHAKING | C2S | `HandshakeC2SPacket` | 0 | 0 | 0 | 0 |
| STATUS | C2S | `QueryRequestC2SPacket` | 0 | 0 | 0 | 0 |
| STATUS | S2C | `QueryResponseS2CPacket` | 0 | 0 | 0 | 0 |
| STATUS | C2S | `QueryPingC2SPacket` | 1 | 1 | 1 | 1 |
| STATUS | S2C | `QueryPongS2CPacket` | 1 | 1 | 1 | 1 |
| LOGIN | C2S | `LoginHelloC2SPacket` | 0 | 0 | 0 | 0 |
| LOGIN | C2S | `LoginKeyC2SPacket` | 1 | 1 | 1 | 1 |
| LOGIN | S2C | `LoginDisconnectS2CPacket` | 0 | 0 | 0 | 0 |
| LOGIN | S2C | `LoginHelloS2CPacket` | 1 | 1 | 1 | 1 |
| LOGIN | S2C | `LoginSuccessS2CPacket` | 2 | 2 | 2 | 2 |
| LOGIN | S2C | `LoginCompressionS2CPacket` | — | 3 | 3 | 3 |
| LOGIN | S2C | `LoginQueryRequestS2CPacket` | — | — | — | 4 |
| PLAY | S2C | `KeepAliveS2CPacket` | 0 | 0 | 3 | 3 |
| PLAY | S2C | `GameJoinS2CPacket` | 1 | 1 | 4 | 4 |
| PLAY | S2C | `ChatMessageS2CPacket` | 2 | 2 | 0 | 0 |
| PLAY | S2C | `PlayerPositionLookS2CPacket` | 8 | 3 | 5 | 5 |
| PLAY | S2C | `CustomPayloadS2CPacket` | 63 | 4 | 1 | 1 |
| PLAY | S2C | `DisconnectS2CPacket` | 64 | 5 | 2 | 2 |
| PLAY | C2S | `KeepAliveC2SPacket` | 0 | 0 | 3 | 3 |
| PLAY | C2S | `PlayerMoveC2SPacket` | 3 | 1 | 4 | 4 |
| PLAY | C2S | `ClientSettingsC2SPacket` | 21 | 2 | 1 | 1 |
| PLAY | C2S | `ClientStatusC2SPacket` | 22 | 3 | 0 | 0 |
| PLAY | C2S | `CustomPayloadC2SPacket` | 23 | 4 | 2 | 2 |

完整注册表（全部 1.7.2–1.14.4、约 1100 条注册记录）见 `packet_ids.txt`；精简表见 `key_ids.txt`。协议号（字节码实测，来自 `HandshakeC2SPacket` 构造器调用/常量）：1.7.2 = `4`、1.7.10 = `5`、1.8 = `47`、1.9.4 = `110`、1.10.2 = `210`、1.11.2 = `316`、1.12.2 = `340`、1.13.2 = `393`；1.14.3/1.14.4 由 `SharedConstants.getGameVersion (()Lcom/mojang/bridge/game/GameVersion;)` → `GameVersion.getProtocolVersion ()I` 动态取得（`getProtocolVersion` 名来自 1.14.4 jar 字节码调用，`com/mojang/bridge/game/GameVersion` 不在 Yarn tiny 中；1.14.4 jar 实测为 498）。

## H. 加密相关类

| 类 | 关键方法（named 描述符，全代际一致） |
|---|---|
| `net/minecraft/network/NetworkEncryptionUtils` (`class_826` / 1.14.3 `class_3515`) | `generateKey ()Ljavax/crypto/SecretKey;`、`generateServerKeyPair ()Ljava/security/KeyPair;`、`generateServerId (Ljava/lang/String;Ljava/security/PublicKey;Ljavax/crypto/SecretKey;)[B`、`hash (Ljava/lang/String;[[B)[B`、`readEncodedPublicKey ([B)Ljava/security/PublicKey;`、`decryptSecretKey (Ljava/security/PrivateKey;[B)Ljavax/crypto/SecretKey;`、`encrypt (Ljava/security/Key;[B)[B`、`decrypt (Ljava/security/Key;[B)[B`、`crypt (ILjava/security/Key;[B)[B`、`crypt (ILjava/lang/String;Ljava/security/Key;)Ljavax/crypto/Cipher;`、`cipherFromKey (ILjava/security/Key;)Ljavax/crypto/Cipher;`（1.8+ 增 `LOGGER:Lorg/apache/logging/log4j/Logger;`） |
| `net/minecraft/network/encryption/PacketEncryptionManager` (`class_1954` / `class_2524`) | 字段 `cipher:Ljavax/crypto/Cipher;`、`conversionBuffer:[B`、`encryptionBuffer:[B`；方法 `toByteArray (Lio/netty/buffer/ByteBuf;)[B`、`encrypt (Lio/netty/buffer/ByteBuf;Lio/netty/buffer/ByteBuf;)V`、`decrypt (Lio/netty/channel/ChannelHandlerContext;Lio/netty/buffer/ByteBuf;)Lio/netty/buffer/ByteBuf;` |
| `net/minecraft/network/encryption/PacketEncryptor` (`class_1956` / `class_2529`) | 字段 `manager:Lnet/minecraft/network/encryption/PacketEncryptionManager;`；Netty `encode (Lio/netty/channel/ChannelHandlerContext;Ljava/lang/Object;Lio/netty/buffer/ByteBuf;)V` + `encode (Lio/netty/channel/ChannelHandlerContext;Lio/netty/buffer/ByteBuf;Lio/netty/buffer/ByteBuf;)V`（1.14.3 内层方法未映射为 `method_10736`） |
| `net/minecraft/network/encryption/PacketDecryptor` (`class_1955` / `class_2528`) | 字段 `manager:Lnet/minecraft/network/encryption/PacketEncryptionManager;`；Netty `decode (Lio/netty/channel/ChannelHandlerContext;Ljava/lang/Object;Ljava/util/List;)V` + `decode (Lio/netty/channel/ChannelHandlerContext;Lio/netty/buffer/ByteBuf;Ljava/util/List;)V`（1.14.3 内层方法未映射为 `method_10735`） |

客户端加密流程对应 `LoginHelloS2CPacket` → `NetworkEncryptionUtils.generateKey()` → `LoginKeyC2SPacket(SecretKey, PublicKey, nonce)` → `ClientConnection.setupEncryption(SecretKey)`；服务端校验用 `generateServerId(String, PublicKey, SecretKey)` + `hash(String, byte[][])` 向 Mojang Session Service 认证。

## I. 共享常量 / 控制台 / Text / 处理器

- `SharedConstants`：1.7.2–1.13.2 为 `net/minecraft/util/SharedConstants` (`class_901`)，1.14.3+ 为 `net/minecraft/SharedConstants` (`class_155`)。
  - 全代际：`isValidChar (C)Z`、`stripInvalidChars (Ljava/lang/String;)Ljava/lang/String;`。
  - 1.7.2–1.8.9：`INVALID_LEVEL_NAME_CHARS:[C`。
  - 1.9.4–1.13.2：`RESOURCE_LEAK_DETECTOR_DISABLED:Lio/netty/util/ResourceLeakDetector$Level;` + `INVALID_LEVEL_NAME_CHARS:[C`（1.13.2 增 `isDevelopment:Z`）。
  - 1.14.3+：`gameVersion:Lcom/mojang/bridge/game/GameVersion;`、`getGameVersion ()Lcom/mojang/bridge/game/GameVersion;`、`RESOURCE_LEAK_DETECTOR_DISABLED`、`isDevelopment:Z`、`INVALID_CHARS_LEVEL_NAME:[C`、`stripSupplementaryChars (Ljava/lang/String;)Ljava/lang/String;`。
- `Bootstrap`：1.7.x 为 `net/minecraft/Bootstrap` (`class_1541`)，字段 `initialized:Z`，方法 `initialize ()V`、`setupDispenserBehavior ()V`；1.8–1.13.2 增 `SYSOUT:Ljava/io/PrintStream;`、`LOGGER:Lorg/apache/logging/log4j/Logger;`、`isInitialized ()Z`、`setOutputStreams ()V`、`println (Ljava/lang/String;)V`；1.14.3+ 为 `class_2966`，`initialize ()V`、`setOutputStreams ()V`、`println (Ljava/lang/String;)V`。
- `net/minecraft/text/Text`：
  - 1.7.2–1.12.2：`asUnformattedString ()Ljava/lang/String;`、`asFormattedString ()Ljava/lang/String;`、`computeValue ()Ljava/lang/String;`、`getSiblings ()Ljava/util/List;`、`copy ()Lnet/minecraft/text/Text;`（1.13.2 去掉 `asUnformattedString`/`computeValue` 命名，改为 `getString ()Ljava/lang/String;`、`asFormattedString ()Ljava/lang/String;`）。
  - 1.14.3+：`getString ()Ljava/lang/String;`、`asString ()Ljava/lang/String;`、`asFormattedString ()Ljava/lang/String;`、`asTruncatedString (I)Ljava/lang/String;`。
  - **反射取纯文本**：优先按代际尝试 `getString`、`asUnformattedString`、`asString`、`asFormattedString`、`computeValue`（描述符均为 `()Ljava/lang/String;`）。
- `net/minecraft/client/util/Texts`（1.8–1.13.2/1.14.4，`class_2293`；1.7.x 无）：`getRenderChatMessage (Ljava/lang/String;Z)Ljava/lang/String;`、`wrapLines (Lnet/minecraft/text/Text;ILnet/minecraft/client/font/TextRenderer;ZZ)Ljava/util/List;`。
- 原版处理器（可作为动态代理/回调参考）：`net/minecraft/client/network/ClientLoginNetworkHandler`（1.7.x `class_1843`，字段 `client:Lnet/minecraft/client/MinecraftClient;`、`connection:Lnet/minecraft/network/ClientConnection;`；1.8+ 增 `profile:Lcom/mojang/authlib/GameProfile;`；1.14.3+ `class_635` 增 `parentGui`、`statusConsumer:Ljava/util/function/Consumer;`）、`ClientPlayNetworkHandler`（`class_1845` / 1.14.3 `class_634`，字段 `connection`、`client`、`world`、`profile` 等）。1.14.3 的 `ClientLoginNetworkHandler` 另有 `joinServerSession (Ljava/lang/String;)Lnet/minecraft/text/Text;`、`method_2894 (Ljava/lang/String;Lnet/minecraft/server/network/packet/LoginKeyC2SPacket;Ljavax/crypto/SecretKey;)V`、`method_2893 (Ljavax/crypto/SecretKey;Lio/netty/util/concurrent/Future;)V`。

## J. Netty Pipeline Handler 名称（字节码实测，来自 `ClientConnection` classfile 字符串常量）

| 版本 | 字符串常量 |
|---|---|
| 1.7.2 | `splitter`、`prepender`、`encrypt`、`decrypt`、`handler` |
| 1.7.10 | 同上 + `disconnect.timeout` |
| 1.8 | `splitter`、`prepender`、`decoder`、`encoder`、`compress`、`decompress`、`encrypt`、`decrypt`、`handler` |
| 1.9.4–1.14.4 | 同 1.8 + `disconnect.timeout`（1.13.2+ 另有 `Timeout`） |

断点：1.7.x **无压缩/包编解码 handler 名**（由 `ClientConnection` 自身 `channelRead0`/`sendImmediately` 处理）；1.8 起 `decoder`/`encoder` 分别对应 `net/minecraft/network/DecoderHandler`、`net/minecraft/network/PacketEncoder`，压缩通过 `compress`/`decompress` 插入；加密阶段插入 `encrypt`（`PacketEncryptor`）/`decrypt`（`PacketDecryptor`）；业务 handler 名为 `handler`，超时处理器名 `disconnect.timeout`。

## K. 反射实现要点与易错点

1. **1.14.3 包布局单独处理**：`HandshakeC2SPacket` 等 C2S 包在 `net/minecraft/server/network/packet/`，S2C 在 `net/minecraft/client/network/packet/`；而 `ClientLoginPacketListener` 回调描述符引用这些路径。1.14.4 与 1.7.2–1.13.2 用 `net/minecraft/network/packet/{c2s,s2c}/...`。
2. **obf 名大量冲突**：Tiny 中同一 obf 名（如 `a`）在同一类里可对应多个 named 方法；且 obf 类名字母在不同版本完全重排（如 ClientConnection：1.7.2 `ef`、1.8 `gr`、1.12.2 `gw`、1.13.2 `hw`、1.14.3 `jb`、1.14.4 `jc`）。务必用 intermediary/named + named 描述符查找，必要时按描述符签名逐个 `getDeclaredMethod` 匹配。
3. **1.14.3 ↔ 1.14.4 jar 映射**：本地 1.14.3 运行时 jar 与 1.14.4 字节码兼容，但 obf 名不同；从 jar 读取的 obf 描述符必须经 `1.14.4 obf → intermediary → 1.14.3 named` 转换，不可直接用 1.14.3 的 `obf→named` 表翻译（字母碰撞严重）。
4. **状态切换**：1.7.x 可直接写 `ClientConnection.state`；1.8+ 状态保存在 `channel.attr(ClientConnection.ATTR_KEY_PROTOCOL)`（`setState` 内部完成），反射应调用 `setState` 而非直接写字段。
5. **加密**：`setupEncryption(SecretKey)` 由客户端在 `LoginKeyC2SPacket` 发送后调用，自动向 pipeline 插入 `encrypt`/`decrypt`；驱动只需按代际构造 `LoginKeyC2SPacket(SecretKey, PublicKey, nonce)`。
6. **压缩**：1.8 起服务端发送 `LoginCompressionS2CPacket(threshold)` 后客户端通过 `onCompression` 调用 `setCompressionThreshold`（1.14.3 名为 `setMinCompressedSize`）；1.7.x 无压缩。
7. **代理监听器**：用 `java.lang.reflect.Proxy` 实现 `ClientQueryPacketListener`/`ClientLoginPacketListener`/`ClientPlayPacketListener`，按接口 named 方法名 + 描述符分派；`setPacketListener` 的参数类型是 `PacketListener`，可直接传入代理实例。

## L. 附：本次分析产出文件

均位于 `C:\Users\12198\AppData\Local\Temp\opencode\community\`：
- `tiny/*.tiny`：11 份 Tiny v1 映射（权威数据源）
- `core_compact.txt`、`core2.txt`、`core_members.txt`、`aux.txt`、`packets.txt`、`handlers.txt`：成员提取
- `inits_matrix.txt`、`inits.txt`：构造器描述符
- `packet_ids.txt`、`key_ids.txt`、`registrations.txt`：注册表 ID 重建
- `handler_names.py`、`protocols.txt`：handler 名称与协议号实测
- `lib.py`、`dump.py`、`classfile.py`、`bytecode.py`、`clinit.py`、`extract_*.py`：分析脚本
