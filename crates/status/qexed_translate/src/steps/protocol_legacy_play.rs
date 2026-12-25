//! 1.7.x–1.20（G1..G13，协议 4/5/47 与 107..763 共 37 个）↔ 779（26.4.1）Play 阶段真实投影跳。
//!
//! 统一转译链模式：在客户端协议 `p` 的唯一默认出边 `(p, next(p))` 上挂本跳
//! （`ProtocolStepLegacyPlay::chain_excluding_for(p)`），其余 40..49 跳为 `IdentityStep`；
//! 出站逆序本跳为最后一跳（779 → p），入站正序本跳为第一跳（p → 779）。
//! 守卫 `ctx.client_protocol == self.from`，且只在 `Stage::Play` 生效。
//!
//! 出站白名单仅 3 帧（`minecraft:login`、`minecraft:player_position`、
//! `minecraft:custom_payload`），其余 779 基准帧一律 `skip() + record_dropped()`
//! （避免仅换 ID 透传错解）；`custom_payload` 在 1.13+ 原样透传现代通道，
//! 1.12.2 及更早映射 `minecraft:brand` → `MC|Brand`、`bungeecord:main` → `BungeeCord`，
//! 1.7.x 另补 `ShortByteArray` 大端长度前缀；Serverbound 沿用
//! `ProtocolStep340` 的基础移动/保活白名单（G1/G2 为 5 项，无 `accept_teleportation`；
//! 1.9+ 为 6 项），其余全部 Drop。1.7.2/1.7.10（4/5）的 `move_player_pos`/`move_player_pos_rot`
//! 线序为 `x, y, stance, z`、`keep_alive` 为 i32，升级时去掉 stance / 扩为 i64 以对齐 779。
//!
//! 1.16+ Join Game 的 `dimensionCodec` / `dimension` 注入 notes-legacy-layouts.md §2.3
//! 已 round-trip 校验的最小合法网络 NBT（`CODEC_NBT` 798 B / `DIM_NBT` 268 B），
//! `worldNames`/`worldType`/`worldName` 固定投影 `"default"`（注册表标识符除外）。

use bytes::BytesMut;
use qexed_packet_id_table::{Direction, Stage, all_protocols};

use crate::chain::TranslationChain;
use crate::context::TranslationContext;
use crate::error::TranslateError;
use crate::packet::TranslatedPacket;
use crate::step::ProtocolStep;

use super::protocol_340;
use super::wire::{
    WireCursor, write_bool, write_f32, write_f64, write_i32, write_i64, write_string, write_varint,
};

/// 已启用真进 Play 的 37 个协议（不含 340，340 走 `ProtocolStep340`）：
/// P2 G1/G2 的 4/5/47 + P0 G3..G6 共 20 个 + P1 NBT 族 G7..G13 共 14 个。
pub const LEGACY_PLAY_PROTOCOLS: &[i32] = &[
    4, 5, 47, 107, 108, 109, 110, 210, 315, 316, 335, 338, 393, 401, 404, 477, 480, 485, 490,
    498, 573, 575, 578, 735, 736, 751, 753, 754, 755, 756, 757, 758, 759, 760, 761, 762, 763,
];

/// 779→各布局族允许投影的 Play Clientbound 包名白名单（仅 3 帧）。
pub const CLIENTBOUND_PROJECTORS: &[&str] = &[
    "minecraft:login",
    "minecraft:player_position",
    "minecraft:custom_payload",
];

/// 各布局族→779 允许升级的 Play Serverbound 包名白名单（1.9+，与 340 一致）。
pub const SERVERBOUND_UPGRADERS: &[&str] = protocol_340::SERVERBOUND_UPGRADERS;

/// G1/G2（4/5/47）→779 允许升级的 Play Serverbound 包名白名单（5 项）。
/// 1.7/1.8 协议表中无 `minecraft:accept_teleportation` 且客户端不发 teleportId 确认包，丢弃。
pub const G1_G2_SERVERBOUND_UPGRADERS: &[&str] = &[
    "minecraft:keep_alive",
    "minecraft:move_player_pos_rot",
    "minecraft:move_player_pos",
    "minecraft:move_player_rot",
    "minecraft:move_player_status_only",
];

/// 1.7.2/1.7.10（4/5）移动/保活包与 779 的布局差异：
/// - `move_player_pos`/`move_player_pos_rot` 在 `x,y` 后多一个 `stance:double`，
///   线序为 `x, y, stance, z`（33B/41B），779 为 `x, y, z`（25B/33B）；
/// - `keep_alive` 为 `i32`（4B），779 为 `i64`（8B）。
const G1_LEGACY_MOVE_STANCE_PROTOCOLS: &[i32] = &[4, 5];

/// `dimensionCodec` 最小合法 NBT（798 B，ViaVersion `dimension-registry-1.16.2.nbt`
/// 截断为 dimension_type + worldgen/biome 各 1 条；来源 notes-legacy-layouts.md §2.3）。
/// 适用于 1.16–1.17.1（735..=756）。
const CODEC_HEX: &str = concat!(
    "0a00000a00186d696e6563726166743a64696d656e73696f6e5f747970650800047479706500186d696e656372616674",
    "3a64696d656e73696f6e5f7479706509000576616c75650a000000010800046e616d6500136d696e6563726166743a6f",
    "766572776f726c640300026964000000000a0007656c656d656e7401000b7069676c696e5f73616665000100076e6174",
    "7572616c0105000d616d6269656e745f6c696768740000000008000a696e66696e696275726e001e6d696e6563726166",
    "743a696e66696e696275726e5f6f766572776f726c640100147265737061776e5f616e63686f725f776f726b73000100",
    "0c6861735f736b796c69676874010100096265645f776f726b73010800076566666563747300136d696e656372616674",
    "3a6f766572776f726c640100096861735f72616964730103000e6c6f676963616c5f6865696768740000010006001063",
    "6f6f7264696e6174655f7363616c653ff0000000000000010009756c7472617761726d0001000b6861735f6365696c69",
    "6e67000000000a00186d696e6563726166743a776f726c6467656e2f62696f6d650800047479706500186d696e656372",
    "6166743a776f726c6467656e2f62696f6d6509000576616c75650a000000010800046e616d6500106d696e6563726166",
    "743a706c61696e730300026964000000000a0007656c656d656e7408000d70726563697069746174696f6e0004726169",
    "6e0a000765666665637473030009736b795f636f6c6f720078a7ff03000f77617465725f666f675f636f6c6f72000505",
    "33030009666f675f636f6c6f7200c0d8ff03000b77617465725f636f6c6f72003f76e40a000a6d6f6f645f736f756e64",
    "03000a7469636b5f64656c6179000017700600066f66667365744000000000000000080005736f756e6400166d696e65",
    "63726166743a616d6269656e742e63617665030013626c6f636b5f7365617263685f657874656e740000000800000500",
    "0564657074683e00000005000b74656d70657261747572653f4ccccd0500057363616c653d4ccccd050008646f776e66",
    "616c6c3ecccccd08000863617465676f72790006706c61696e7300000000",
);

/// `dimension` 最小合法 NBT（268 B，与 `CODEC_NBT` 内的 `DIM_TYPE` 同字段）。
const DIM_HEX: &str = concat!(
    "0a000001000b7069676c696e5f73616665000100076e61747572616c0105000d616d6269656e745f6c69676874000000",
    "0008000a696e66696e696275726e001e6d696e6563726166743a696e66696e696275726e5f6f766572776f726c640100",
    "147265737061776e5f616e63686f725f776f726b730001000c6861735f736b796c69676874010100096265645f776f72",
    "6b73010800076566666563747300136d696e6563726166743a6f766572776f726c640100096861735f72616964730103",
    "000e6c6f676963616c5f68656967687400000100060010636f6f7264696e6174655f7363616c653ff000000000000001",
    "0009756c7472617761726d0001000b6861735f6365696c696e670000",
);

/// 1.17 (755/756) `dimensionCodec` 823 B: 1.16.2 + min_y=0, height=256;
/// `infiniburn` is still ResourceLocation (no # prefix).
const CODEC_117_HEX: &str = concat!(
    "0a00000a00186d696e6563726166743a64696d656e73696f6e5f747970650800047479706500186d696e6563726166743a64",
    "696d656e73696f6e5f7479706509000576616c75650a000000010800046e616d6500136d696e6563726166743a6f76657277",
    "6f726c640300026964000000000a0007656c656d656e7401000b7069676c696e5f73616665000100076e61747572616c0105",
    "000d616d6269656e745f6c696768740000000008000a696e66696e696275726e001e6d696e6563726166743a696e66696e69",
    "6275726e5f6f766572776f726c640100147265737061776e5f616e63686f725f776f726b730001000c6861735f736b796c69",
    "676874010100096265645f776f726b73010800076566666563747300136d696e6563726166743a6f766572776f726c640100",
    "096861735f7261696473010300056d696e5f79000000000300066865696768740000010003000e6c6f676963616c5f686569",
    "67687400000100060010636f6f7264696e6174655f7363616c653ff0000000000000010009756c7472617761726d0001000b",
    "6861735f6365696c696e67000000000a00186d696e6563726166743a776f726c6467656e2f62696f6d650800047479706500",
    "186d696e6563726166743a776f726c6467656e2f62696f6d6509000576616c75650a000000010800046e616d6500106d696e",
    "6563726166743a706c61696e730300026964000000000a0007656c656d656e7408000d70726563697069746174696f6e0004",
    "7261696e0a000765666665637473030009736b795f636f6c6f720078a7ff03000f77617465725f666f675f636f6c6f720005",
    "0533030009666f675f636f6c6f7200c0d8ff03000b77617465725f636f6c6f72003f76e40a000a6d6f6f645f736f756e6403",
    "000a7469636b5f64656c6179000017700600066f66667365744000000000000000080005736f756e6400166d696e65637261",
    "66743a616d6269656e742e63617665030013626c6f636b5f7365617263685f657874656e7400000008000005000564657074",
    "683e00000005000b74656d70657261747572653f4ccccd0500057363616c653d4ccccd050008646f776e66616c6c3ecccccd",
    "08000863617465676f72790006706c61696e7300000000",
);

/// 1.17 (755/756) `dimension` 293 B.
const DIM_117_HEX: &str = concat!(
    "0a000001000b7069676c696e5f73616665000100076e61747572616c0105000d616d6269656e745f6c696768740000000008",
    "000a696e66696e696275726e001e6d696e6563726166743a696e66696e696275726e5f6f766572776f726c64010014726573",
    "7061776e5f616e63686f725f776f726b730001000c6861735f736b796c69676874010100096265645f776f726b7301080007",
    "6566666563747300136d696e6563726166743a6f766572776f726c640100096861735f7261696473010300056d696e5f7900",
    "0000000300066865696768740000010003000e6c6f676963616c5f68656967687400000100060010636f6f7264696e617465",
    "5f7363616c653ff0000000000000010009756c7472617761726d0001000b6861735f6365696c696e670000",
);

const CODEC_117_NBT: [u8; 823] = decode_hex::<823>(CODEC_117_HEX);
const DIM_117_NBT: [u8; 293] = decode_hex::<293>(DIM_117_HEX);

const fn hex_nibble(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        _ => panic!("invalid lowercase hex digit"),
    }
}

const fn decode_hex<const N: usize>(hex: &str) -> [u8; N] {
    let bytes = hex.as_bytes();
    let mut out = [0_u8; N];
    let mut i = 0;
    while i < N {
        out[i] = (hex_nibble(bytes[2 * i]) << 4) | hex_nibble(bytes[2 * i + 1]);
        i += 1;
    }
    out
}

const CODEC_NBT: [u8; 798] = decode_hex::<798>(CODEC_HEX);
const DIM_NBT: [u8; 268] = decode_hex::<268>(DIM_HEX);
const _: () = assert!(CODEC_NBT[0] == 0x0a && CODEC_NBT[1] == 0 && CODEC_NBT[2] == 0);
const _: () = assert!(DIM_NBT[0] == 0x0a && DIM_NBT[1] == 0 && DIM_NBT[2] == 0);

/// 1.18+ `dimensionCodec`?824 B??? 1.16.2 `CODEC_HEX` ???? 1.18.2 ??
/// `DimensionType.CODEC` ?? `min_y=-64`?`height=384`?`logical_height` ?? 384?
/// ?? `infiniburn` ??? `#minecraft:infiniburn_overworld`?TagKey.hashedCodec ?? `#` ????
const CODEC_118_HEX: &str = concat!(
    "0a00000a00186d696e6563726166743a64696d656e73696f6e5f747970650800047479706500186d696e6563726166743a64",
    "696d656e73696f6e5f7479706509000576616c75650a000000010800046e616d6500136d696e6563726166743a6f76657277",
    "6f726c640300026964000000000a0007656c656d656e7401000b7069676c696e5f73616665000100076e61747572616c0105",
    "000d616d6269656e745f6c696768740000000008000a696e66696e696275726e001f236d696e6563726166743a696e66696e",
    "696275726e5f6f766572776f726c640100147265737061776e5f616e63686f725f776f726b730001000c6861735f736b796c",
    "69676874010100096265645f776f726b73010800076566666563747300136d696e6563726166743a6f766572776f726c6401",
    "00096861735f7261696473010300056d696e5f79ffffffc00300066865696768740000018003000e6c6f676963616c5f6865",
    "6967687400000180060010636f6f7264696e6174655f7363616c653ff0000000000000010009756c7472617761726d000100",
    "0b6861735f6365696c696e67000000000a00186d696e6563726166743a776f726c6467656e2f62696f6d6508000474797065",
    "00186d696e6563726166743a776f726c6467656e2f62696f6d6509000576616c75650a000000010800046e616d6500106d69",
    "6e6563726166743a706c61696e730300026964000000000a0007656c656d656e7408000d70726563697069746174696f6e00",
    "047261696e0a000765666665637473030009736b795f636f6c6f720078a7ff03000f77617465725f666f675f636f6c6f7200",
    "050533030009666f675f636f6c6f7200c0d8ff03000b77617465725f636f6c6f72003f76e40a000a6d6f6f645f736f756e64",
    "03000a7469636b5f64656c6179000017700600066f66667365744000000000000000080005736f756e6400166d696e656372",
    "6166743a616d6269656e742e63617665030013626c6f636b5f7365617263685f657874656e74000000080000050005646570",
    "74683e00000005000b74656d70657261747572653f4ccccd0500057363616c653d4ccccd050008646f776e66616c6c3ecccc",
    "cd08000863617465676f72790006706c61696e7300000000",
);

/// 1.18+ `dimension` NBT?294 B??? `CODEC_118_HEX` ?? `DIM_TYPE` ????
const DIM_118_HEX: &str = concat!(
    "0a000001000b7069676c696e5f73616665000100076e61747572616c0105000d616d6269656e745f6c696768740000000008",
    "000a696e66696e696275726e001f236d696e6563726166743a696e66696e696275726e5f6f766572776f726c640100147265",
    "737061776e5f616e63686f725f776f726b730001000c6861735f736b796c69676874010100096265645f776f726b73010800",
    "076566666563747300136d696e6563726166743a6f766572776f726c640100096861735f7261696473010300056d696e5f79",
    "ffffffc00300066865696768740000018003000e6c6f676963616c5f68656967687400000180060010636f6f7264696e6174",
    "655f7363616c653ff0000000000000010009756c7472617761726d0001000b6861735f6365696c696e670000",
);

const CODEC_118_NBT: [u8; 824] = decode_hex::<824>(CODEC_118_HEX);
const DIM_118_NBT: [u8; 294] = decode_hex::<294>(DIM_118_HEX);
const _: () = assert!(CODEC_118_NBT[0] == 0x0a && CODEC_118_NBT[1] == 0 && CODEC_118_NBT[2] == 0);
const _: () = assert!(DIM_118_NBT[0] == 0x0a && DIM_118_NBT[1] == 0 && DIM_118_NBT[2] == 0);

/// 779 Play `minecraft:login` 61B 按字段语义解析后的投影输入。
struct Login779 {
    player_id: i32,
    hardcore: bool,
    game_mode: u8,
    dimension_id: i32,
    max_players: i32,
    level_type: &'static str,
    view_distance: i32,
    simulation_distance: i32,
    reduced_debug_info: bool,
    show_death_screen: bool,
    is_flat: bool,
}

/// 1.9+ 短布局族与 1.16+ NBT 族参数化真实跳，`from_version=from, to_version=next(from)`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtocolStepLegacyPlay {
    from: i32,
    to: i32,
}

impl ProtocolStepLegacyPlay {
    pub fn new(from: i32, to: i32) -> Self {
        Self { from, to }
    }

    /// 查询默认链中 `protocol` 唯一出边 `(protocol, next(protocol))` 的目标。
    pub fn next_protocol(protocol: i32) -> Option<i32> {
        all_protocols()
            .windows(2)
            .find(|pair| pair[0] as i32 == protocol)
            .map(|pair| pair[1] as i32)
    }

    /// 构造一条默认链，排除 `(protocol, next(protocol))` 并挂上本真实跳。
    pub fn chain_excluding_for(protocol: i32) -> TranslationChain {
        let to = Self::next_protocol(protocol).unwrap_or_else(|| {
            panic!("ProtocolStepLegacyPlay: protocol {protocol} 无默认链出边")
        });
        TranslationChain::builder()
            .with_default_identity_chain_excluding(&[(protocol, to)])
            .step(Self::new(protocol, to))
            .build()
    }

    fn drop_packet(packet: &mut TranslatedPacket, ctx: &mut TranslationContext) {
        packet.skip();
        ctx.stats.record_dropped();
    }

    /// 逐字段解析 779 61B `minecraft:login`（与 `ProtocolStep340` 同源语义）。
    fn parse_login_779(payload: &[u8]) -> Result<Login779, TranslateError> {
        let mut reader = WireCursor::new(payload);
        let player_id = reader.read_i32()?;
        let hardcore = reader.read_bool()?;
        let levels_count = reader.read_varint()?;
        if !(0..=64).contains(&levels_count) {
            return Err(TranslateError::FrameDecode(format!(
                "login levels 数量非法: {levels_count}"
            )));
        }
        for _ in 0..levels_count {
            let _ = reader.read_string()?;
        }
        let max_players = reader.read_varint()?;
        let view_distance = reader.read_varint()?;
        let simulation_distance = reader.read_varint()?;
        let reduced_debug_info = reader.read_bool()?;
        let show_death_screen = reader.read_bool()?;
        let _do_limited_crafting = reader.read_bool()?;

        let _dimension_type = reader.read_varint()?;
        let dimension = reader.read_string()?;
        let game_type = reader.read_varint()?;
        let _previous_game_type = reader.read_varint()?;
        let is_flat = reader.read_bool()?;
        if reader.read_bool()? {
            let _death_dimension = reader.read_string()?;
            let _death_pos = reader.read_i64()?;
        }
        let _portal_cooldown = reader.read_varint()?;
        let _sea_level = reader.read_varint()?;
        let _online_mode = reader.read_bool()?;
        let _enforces_secure_chat = reader.read_bool()?;
        reader.ensure_consumed()?;

        if !(0..=7).contains(&game_type) {
            return Err(TranslateError::FrameDecode(format!(
                "login gameType 越界: {game_type}"
            )));
        }
        let game_mode = ((u8::from(hardcore)) << 3) | (game_type as u8);
        let dimension_id = match dimension.as_str() {
            "minecraft:the_nether" => -1,
            "minecraft:the_end" => 1,
            _ => 0,
        };
        // 严禁把 "minecraft:overworld"（19 字符）透传给 readString(16) 的 levelType/worldName/worldType。
        let level_type = if is_flat { "flat" } else { "default" };
        Ok(Login779 {
            player_id,
            hardcore,
            game_mode,
            dimension_id,
            max_players,
            level_type,
            view_distance: view_distance.max(0),
            simulation_distance: simulation_distance.max(0),
            reduced_debug_info,
            show_death_screen,
            is_flat,
        })
    }

    /// 写 `worldNames: Array<String>` = `["minecraft:overworld"]`（21 B）。
    fn write_world_names(out: &mut BytesMut) {
        write_varint(out, 1);
        write_string(out, "minecraft:overworld");
    }

    /// 写 G7..G13 公共尾部：`hashedSeed, maxPlayers, viewDistance, [simulationDistance],
    /// reducedDebugInfo, enableRespawnScreen, isDebug, isFlat, [death], [portalCooldown]`。
    fn write_nbt_tail(out: &mut BytesMut, login: &Login779, max_players_u8: bool, simulation_distance: bool) {
        write_i64(out, 0); // hashedSeed
        if max_players_u8 {
            out.extend_from_slice(&[login.max_players.clamp(0, 255) as u8]);
        } else {
            write_varint(out, login.max_players);
        }
        write_varint(out, login.view_distance);
        if simulation_distance {
            write_varint(out, login.simulation_distance);
        }
        write_bool(out, login.reduced_debug_info);
        write_bool(out, login.show_death_screen); // enableRespawnScreen
        write_bool(out, false); // isDebug
        write_bool(out, login.is_flat);
    }

    /// 779 `minecraft:login` 61B → G1..G13 Join Game 精确载荷。
    fn project_login(packet: &mut TranslatedPacket, protocol: i32) -> Result<(), TranslateError> {
        let login = Self::parse_login_779(&packet.payload)?;
        let mut out = BytesMut::with_capacity(1280);
        write_i32(&mut out, login.player_id);

        match protocol {
            // G1（4, 5）：dimension:i8，含 difficulty，无 reducedDebugInfo（16B 载荷）。
            4 | 5 => {
                out.extend_from_slice(&[login.game_mode]);
                out.extend_from_slice(&[
                    login.dimension_id as i8 as u8,
                    2,
                    login.max_players.clamp(0, 255) as u8,
                ]);
                write_string(&mut out, login.level_type);
            }
            // G2（47）：同 G1 + reducedDebugInfo:bool（17B 载荷）。
            47 => {
                out.extend_from_slice(&[login.game_mode]);
                out.extend_from_slice(&[
                    login.dimension_id as i8 as u8,
                    2,
                    login.max_players.clamp(0, 255) as u8,
                ]);
                write_string(&mut out, login.level_type);
                write_bool(&mut out, login.reduced_debug_info);
            }
            // G3（107）：dimension:i8，含 difficulty，末尾 reducedDebugInfo（17B 载荷）。
            107 => {
                out.extend_from_slice(&[login.game_mode]);
                out.extend_from_slice(&[login.dimension_id as i8 as u8, 2, login.max_players.clamp(0, 255) as u8]);
                write_string(&mut out, login.level_type);
                write_bool(&mut out, login.reduced_debug_info);
            }
            // G4（108..=404）：1.9.1 起 dimension 为 i32，含 difficulty，末尾 reducedDebugInfo（20B 载荷）。
            108..=404 => {
                out.extend_from_slice(&[login.game_mode]);
                write_i32(&mut out, login.dimension_id);
                out.extend_from_slice(&[2, login.max_players.clamp(0, 255) as u8]);
                write_string(&mut out, login.level_type);
                write_bool(&mut out, login.reduced_debug_info);
            }
            // G5（477..498）：dimension:i32，删 difficulty，增 viewDistance（20B 载荷）。
            477..=498 => {
                out.extend_from_slice(&[login.game_mode]);
                write_i32(&mut out, login.dimension_id);
                out.extend_from_slice(&[login.max_players.clamp(0, 255) as u8]);
                write_string(&mut out, login.level_type);
                write_varint(&mut out, login.view_distance);
                write_bool(&mut out, login.reduced_debug_info);
            }
            // G6（573..578）：G5 + hashedSeed:i64（dimension 后）+ enableRespawnScreen（29B 载荷）。
            573..=578 => {
                out.extend_from_slice(&[login.game_mode]);
                write_i32(&mut out, login.dimension_id);
                write_i64(&mut out, 0); // hashedSeed
                out.extend_from_slice(&[login.max_players.clamp(0, 255) as u8]);
                write_string(&mut out, login.level_type);
                write_varint(&mut out, login.view_distance);
                write_bool(&mut out, login.reduced_debug_info);
                write_bool(&mut out, login.show_death_screen);
            }
            // G7（735, 736）：1.16 Join Game，无 isHardcore，dimension:String="minecraft:overworld"，
            // maxPlayers:u8，无 simulationDistance；注册表 NBT 为 `{"dimension":[...]}`，
            // 由官方映射 joined-1.16.jar 的 RegistryHolder.CODEC 直接编码生成。
            735 | 736 => {
                out.extend_from_slice(&[login.game_mode, 0]); // gameMode, previousGameMode:u8
                Self::write_world_names(&mut out);
                out.extend_from_slice(include_bytes!("../../assets/codec/1.16.nbt"));
                write_string(&mut out, "minecraft:overworld"); // dimension（注册表标识符，不受 16 字符限）
                write_string(&mut out, login.level_type); // worldName
                Self::write_nbt_tail(&mut out, &login, true, false);
            }
            // G8（751, 753, 754）：前置 isHardcore，maxPlayers:VarInt，dimension:DIM_NBT（1116B 载荷）。
            751 | 753 | 754 => {
                write_bool(&mut out, login.hardcore);
                out.extend_from_slice(&[login.game_mode, 0]); // gameMode, previousGameMode:u8
                Self::write_world_names(&mut out);
                out.extend_from_slice(&CODEC_NBT);
                out.extend_from_slice(&DIM_NBT);
                write_string(&mut out, login.level_type); // worldName
                Self::write_nbt_tail(&mut out, &login, false, false);
            }
            // G9（755, 756）：同 G8，previousGameMode 改 i8（0）；position 末尾增 dismountVehicle。
            755 | 756 => {
                write_bool(&mut out, login.hardcore);
                out.extend_from_slice(&[login.game_mode, 0]); // gameMode, previousGameMode:i8=0
                Self::write_world_names(&mut out);
                out.extend_from_slice(&CODEC_117_NBT);
                out.extend_from_slice(&DIM_117_NBT);
                write_string(&mut out, login.level_type);
                Self::write_nbt_tail(&mut out, &login, false, false);
            }
            // G10（757, 758）：G9 + viewDistance 后增 simulationDistance:VarInt。
            // 1.18 起 DimensionType 必须包含 min_y / height，logical_height 改为 384；
            // 1.18（757）的 infiniburn 无 `#` 前缀，由官方映射 joined-1.18.jar 的 codec 直接编码生成。
            757 => {
                write_bool(&mut out, login.hardcore);
                out.extend_from_slice(&[login.game_mode, 0]);
                Self::write_world_names(&mut out);
                out.extend_from_slice(include_bytes!("../../assets/codec/1.18.nbt"));
                out.extend_from_slice(include_bytes!("../../assets/codec/1.18.dim.nbt"));
                write_string(&mut out, login.level_type);
                Self::write_nbt_tail(&mut out, &login, false, true);
            }
            758 => {
                write_bool(&mut out, login.hardcore);
                out.extend_from_slice(&[login.game_mode, 0]);
                Self::write_world_names(&mut out);
                out.extend_from_slice(&CODEC_118_NBT);
                out.extend_from_slice(&DIM_118_NBT);
                write_string(&mut out, login.level_type);
                Self::write_nbt_tail(&mut out, &login, false, true);
            }
            // G11（759, 760, 761）：删 dimension NBT，改平铺 worldType="default"，末尾 death:Option=空（883B 载荷）。
            // 注册表 NBT 由各版本官方映射 joined jar 的 RegistryAccess.NETWORK_CODEC 直接编码生成。
            759 => {
                write_bool(&mut out, login.hardcore);
                out.extend_from_slice(&[login.game_mode, 0]);
                Self::write_world_names(&mut out);
                out.extend_from_slice(include_bytes!("../../assets/codec/1.19.nbt"));
                write_string(&mut out, login.level_type); // worldType
                write_string(&mut out, login.level_type); // worldName
                Self::write_nbt_tail(&mut out, &login, false, true);
                write_bool(&mut out, false); // death = 空
            }
            760 => {
                write_bool(&mut out, login.hardcore);
                out.extend_from_slice(&[login.game_mode, 0]);
                Self::write_world_names(&mut out);
                out.extend_from_slice(include_bytes!("../../assets/codec/1.19.1.nbt"));
                write_string(&mut out, login.level_type); // worldType
                write_string(&mut out, login.level_type); // worldName
                Self::write_nbt_tail(&mut out, &login, false, true);
                write_bool(&mut out, false); // death = 空
            }
            761 => {
                write_bool(&mut out, login.hardcore);
                out.extend_from_slice(&[login.game_mode, 0]);
                Self::write_world_names(&mut out);
                out.extend_from_slice(include_bytes!("../../assets/codec/1.19.2.nbt"));
                write_string(&mut out, login.level_type); // worldType
                write_string(&mut out, login.level_type); // worldName
                Self::write_nbt_tail(&mut out, &login, false, true);
                write_bool(&mut out, false); // death = 空
            }
            // G12（762）：同 G11，position 删除 dismountVehicle（1.19.4 注册表 NBT 含 has_precipitation / monster_spawn_block_light_limit）。
            762 => {
                write_bool(&mut out, login.hardcore);
                out.extend_from_slice(&[login.game_mode, 0]);
                Self::write_world_names(&mut out);
                out.extend_from_slice(include_bytes!("../../assets/codec/1.19.4.nbt"));
                write_string(&mut out, login.level_type);
                write_string(&mut out, login.level_type);
                Self::write_nbt_tail(&mut out, &login, false, true);
                write_bool(&mut out, false); // death
            }
            // G13（763）：同 G12 + 末尾 portalCooldown:VarInt=0（884B 载荷）。
            763 => {
                write_bool(&mut out, login.hardcore);
                out.extend_from_slice(&[login.game_mode, 0]);
                Self::write_world_names(&mut out);
                out.extend_from_slice(include_bytes!("../../assets/codec/1.20.1.nbt"));
                write_string(&mut out, login.level_type);
                write_string(&mut out, login.level_type);
                Self::write_nbt_tail(&mut out, &login, false, true);
                write_bool(&mut out, false); // death
                write_varint(&mut out, 0); // portalCooldown
            }
            other => {
                return Err(TranslateError::FrameDecode(format!(
                    "ProtocolStepLegacyPlay 未支持 Join Game 布局的协议: {other}"
                )));
            }
        }
        packet.payload = out;
        Ok(())
    }

    /// 779 `minecraft:custom_payload` → 目标协议布局。
    ///
    /// - 1.13+（>= 393）：现代通道（含 `bungeecord:main`）合法，载荷原样透传；
    /// - 1.12.2 及更早：只允许无命名空间通道，`minecraft:brand` → `MC|Brand`、
    ///   `bungeecord:main` → `BungeeCord`，其余含 `:` 的通道（预 1.13 非法）丢弃；
    /// - 1.7.x（4/5）：`data` 为 `ShortByteArray`（2 字节大端长度前缀）。
    fn project_custom_payload(
        packet: &mut TranslatedPacket,
        protocol: i32,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let channel = reader.read_string()?;
        let consumed = packet.payload.len() - reader.remaining();
        let data = packet.payload.split_off(consumed);
        let target_channel = if protocol >= 393 {
            channel
        } else {
            match channel.as_str() {
                "minecraft:brand" => "MC|Brand".to_string(),
                "bungeecord:main" => "BungeeCord".to_string(),
                other if other.contains(':') || other.is_empty() => {
                    Self::drop_packet(packet, ctx);
                    return Ok(());
                }
                other => other.to_string(),
            }
        };
        let extra = if protocol <= 5 { 2 } else { 0 };
        let mut out =
            BytesMut::with_capacity(target_channel.len() + 1 + extra + data.len());
        write_string(&mut out, &target_channel);
        if protocol <= 5 {
            let len = u16::try_from(data.len()).map_err(|_| {
                TranslateError::FrameDecode(format!(
                    "custom_payload data {} 字节超出 1.7 ShortByteArray 上限",
                    data.len()
                ))
            })?;
            out.extend_from_slice(&len.to_be_bytes());
        }
        out.extend_from_slice(&data);
        packet.payload = out;
        Ok(())
    }

    /// 779 `minecraft:player_position` 61B → 33B 载荷（G1/G2，无 teleportId）。
    ///
    /// `4 | 5`：末字节 `onGround:bool=0`（779 基准无 onGround 位，恒 false）；
    /// `47`：末字节 `flags:i8`（779 flags 低 5 位语义一致）。
    fn project_position_33(packet: &mut TranslatedPacket, protocol: i32) -> Result<(), TranslateError> {
        let mut out = Self::project_position_common(packet)?;
        out.truncate(33); // 去掉 34B 末尾的 teleportId:VarInt
        if protocol != 47 {
            out[32] = 0; // onGround = false
        }
        packet.payload = out;
        Ok(())
    }

    /// 779 `minecraft:player_position` 61B → 34B 载荷（G3..G8、G12、G13）。
    ///
    /// 779 载荷：`id:VarInt, x,y,z,dx,dy,dz:f64, yaw,pitch:f32, flags:u32 BE`；
    /// 目标载荷：`x,y,z:f64, yaw,pitch:f32, flags:i8, teleportId:VarInt`。
    fn project_position_34(packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
        packet.payload = Self::project_position_common(packet)?;
        Ok(())
    }

    /// 779 `minecraft:player_position` 61B → 35B 载荷（G9..G11，末尾 `dismountVehicle:bool=0`）。
    fn project_position_35(packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
        let mut out = Self::project_position_common(packet)?;
        out.extend_from_slice(&[0]); // dismountVehicle = false
        packet.payload = out;
        Ok(())
    }

    fn project_position_common(packet: &mut TranslatedPacket) -> Result<BytesMut, TranslateError> {
        let mut reader = WireCursor::new(&packet.payload);
        let teleport_id = reader.read_varint()?;
        let x = reader.read_f64()?;
        let y = reader.read_f64()?;
        let z = reader.read_f64()?;
        let _dx = reader.read_f64()?;
        let _dy = reader.read_f64()?;
        let _dz = reader.read_f64()?;
        let yaw = reader.read_f32()?;
        let pitch = reader.read_f32()?;
        let flags = reader.read_u32()?;
        reader.ensure_consumed()?;

        let mut out = BytesMut::with_capacity(35);
        write_f64(&mut out, x);
        write_f64(&mut out, y);
        write_f64(&mut out, z);
        write_f32(&mut out, yaw);
        write_f32(&mut out, pitch);
        out.extend_from_slice(&[(flags & 0x1f) as i8 as u8]);
        write_varint(&mut out, teleport_id);
        Ok(out)
    }

    /// 1.7.2/1.7.10（4/5）Serverbound 基础包 → 779 布局。
    ///
    /// - `move_player_pos`/`move_player_pos_rot`：读取 `x, y, stance, z`（1.7.x 线序，
    ///   第 3 个 double 为 stance、第 4 个为 z），丢弃 stance 后重编码为 779 的
    ///   `x, y, z[, yaw, pitch], onGround`；
    /// - `keep_alive`：`i32` → `i64`；
    /// - `move_player_rot`/`move_player_status_only` 与 779 布局一致，交由公共校验。
    fn upgrade_g1_serverbound(packet: &mut TranslatedPacket) -> Result<(), TranslateError> {
        match packet.name.as_str() {
            "minecraft:move_player_pos_rot" | "minecraft:move_player_pos" => {
                let mut reader = WireCursor::new(&packet.payload);
                let x = reader.read_f64()?;
                let y = reader.read_f64()?;
                let _stance = reader.read_f64()?;
                let z = reader.read_f64()?;
                let mut out = BytesMut::with_capacity(packet.payload.len() - 8);
                write_f64(&mut out, x);
                write_f64(&mut out, y);
                write_f64(&mut out, z);
                if packet.name == "minecraft:move_player_pos_rot" {
                    let yaw = reader.read_f32()?;
                    let pitch = reader.read_f32()?;
                    write_f32(&mut out, yaw);
                    write_f32(&mut out, pitch);
                }
                let on_ground = reader.read_bool()?;
                write_bool(&mut out, on_ground);
                reader.ensure_consumed()?;
                packet.payload = out;
                Ok(())
            }
            "minecraft:keep_alive" => {
                let mut reader = WireCursor::new(&packet.payload);
                let time = reader.read_i32()?;
                reader.ensure_consumed()?;
                let mut out = BytesMut::with_capacity(8);
                write_i64(&mut out, i64::from(time));
                packet.payload = out;
                Ok(())
            }
            _ => protocol_340::ProtocolStep340::verify_serverbound(packet),
        }
    }
}

impl ProtocolStep for ProtocolStepLegacyPlay {
    fn from_version(&self) -> i32 {
        self.from
    }

    fn to_version(&self) -> i32 {
        self.to
    }

    fn translate_clientbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        if ctx.client_protocol != self.from || packet.direction != Direction::Clientbound {
            return Ok(());
        }
        if packet.stage != Stage::Play
            || !CLIENTBOUND_PROJECTORS.contains(&packet.name.as_str())
        {
            Self::drop_packet(packet, ctx);
            return Ok(());
        }
        match packet.name.as_str() {
            "minecraft:login" => Self::project_login(packet, self.from),
            "minecraft:player_position" => {
                if (4..=47).contains(&self.from) {
                    Self::project_position_33(packet, self.from)
                } else if (755..=761).contains(&self.from) {
                    Self::project_position_35(packet)
                } else {
                    Self::project_position_34(packet)
                }
            }
            "minecraft:custom_payload" => {
                Self::project_custom_payload(packet, self.from, ctx)
            }
            _ => unreachable!("whitelist checked above"),
        }
    }

    fn translate_serverbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        if ctx.client_protocol != self.from || packet.direction != Direction::Serverbound {
            return Ok(());
        }
        let whitelist = if (4..=47).contains(&self.from) {
            G1_G2_SERVERBOUND_UPGRADERS
        } else {
            SERVERBOUND_UPGRADERS
        };
        if packet.stage != Stage::Play || !whitelist.contains(&packet.name.as_str()) {
            Self::drop_packet(packet, ctx);
            return Ok(());
        }
        if G1_LEGACY_MOVE_STANCE_PROTOCOLS.contains(&self.from) {
            return Self::upgrade_g1_serverbound(packet);
        }
        protocol_340::ProtocolStep340::verify_serverbound(packet)
    }
}
