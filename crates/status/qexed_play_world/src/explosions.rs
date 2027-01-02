//! 原版 TNT 引信与爆炸计算（半径 3.4、80 tick 引信、抗性过滤与距离衰减伤害），
//! 以及 26.4.1 客户端可见的引燃/爆炸帧（PRIMED_TNT 实体、粒子与音效）。

use crate::codec::{
    ENTITY_DATA_INT, PACKET_ADD_ENTITY, PACKET_SET_ENTITY_DATA, add_entity_payload,
    set_entity_data_payload, write_varint,
};
use crate::registry::Registry;
use crate::sound::{SOURCE_BLOCK, sound_frame};

pub const TNT_UNSTABLE_STATE: &str = "minecraft:tnt[unstable=true]";
pub const TNT_STABLE_STATE: &str = "minecraft:tnt[unstable=false]";
pub const FUSE_TICKS: u64 = 80;
pub const EXPLOSION_RADIUS: f64 = 3.4;
pub const MAX_EXPLOSION_DAMAGE: f32 = 8.0;

/// 779 `minecraft:explode`（Play / Clientbound，包 ID 37）。
pub const PACKET_EXPLODE: &str = "minecraft:explode";

/// 26.4.1 `BuiltInRegistries.ENTITY_TYPE` 中引燃 TNT 实体注册名为 `minecraft:tnt`，ID 138
/// （方块 `minecraft:tnt` 点燃后移除并生成 `PrimedTnt` 实体）。
pub const PRIMED_TNT_ENTITY_TYPE: &str = "minecraft:tnt";
pub const ENTITY_PRIMED_TNT: i32 = 138;
/// `PrimedTnt.DEFAULT_FUSE_TIME = 80`（4 秒 @ 20 TPS），`explosionPower = 4.0`。
/// 原版爆炸中心在实体位置之上 `0.0625` 格，实体位于方块底面中心 `+0.5`。
pub const PRIMED_TNT_EXPLOSION_Y_OFFSET: f64 = 0.0625;
/// 26.4.1 默认 TNT 方块状态 ID（`minecraft:tnt[unstable=false]`）。
pub const TNT_DEFAULT_BLOCK_STATE_ID: u32 = 3834;
/// `PrimedTnt.DATA_FUSE_ID`：Entity 定义 8 个字段后的第 9 个（index 8，INT 序列化器）。
pub const PRIMED_TNT_DATA_FUSE_ID: u8 = 8;
/// `PrimedTnt.DATA_BLOCK_STATE_ID`（index 9，BLOCK_STATE 序列化器 ID 14）。
pub const PRIMED_TNT_DATA_BLOCK_STATE_ID: u8 = 9;
pub const ENTITY_DATA_BLOCK_STATE: i32 = 14;

/// 粒子注册表 ID（26.4.1 `BuiltInRegistries.PARTICLE_TYPE`）。
pub const PARTICLE_EXPLOSION: i32 = 30;
pub const PARTICLE_EXPLOSION_EMITTER: i32 = 29;

/// 音效资源名（26.4.1 `BuiltInRegistries.SOUND_EVENT`）。
pub const SOUND_TNT_PRIMED: &str = "minecraft:entity.tnt.primed";
pub const SOUND_GENERIC_EXPLODE: &str = "minecraft:entity.generic.explode";

/// 26.4.1 `ServerExplosion#hurtEntities` 对非生物实体（含 `PrimedTnt`）的爆炸冲量。
///
/// 原版字节码要点（`ServerExplosion` / `ExplosionDamageCalculator` / `Entity`）：
/// - `radius2 = radius * 2.0`（TNT power 4 → 半径 3.4 → `radius2 = 6.8`），
///   仅处理 `distance = |entity.position() - center| <= radius2` 的实体；
/// - 方向为 `PrimedTnt.position().subtract(center).normalize()`（非 PrimedTnt 取 eyePosition）；
/// - `strength = (1 - distance / radius2) * seenPercent * knockbackMultiplier * (1 - knockbackResistance)`，
///   默认 `knockbackMultiplier = 1.0`，PrimedTnt 非 LivingEntity，爆炸击退抗性为 0；
/// - `Entity#pushFromExplosion` → `push` → `addDeltaMovement`（叠加到当前 delta）。
pub fn explosion_entity_knockback(
    center: (f64, f64, f64),
    entity_position: (f64, f64, f64),
    radius: f64,
    seen_percent: f64,
) -> Option<(f64, f64, f64)> {
    let radius2 = radius * 2.0;
    if radius2 <= 0.0 || seen_percent <= 0.0 {
        return None;
    }
    let dx = entity_position.0 - center.0;
    let dy = entity_position.1 - center.1;
    let dz = entity_position.2 - center.2;
    let distance = (dx * dx + dy * dy + dz * dz).sqrt();
    if distance > radius2 {
        return None;
    }
    // 原版 Vec3.normalize 对零向量返回 ZERO，冲量为零。
    if distance == 0.0 {
        return Some((0.0, 0.0, 0.0));
    }
    let strength = ((1.0 - distance / radius2) * seen_percent.clamp(0.0, 1.0)).max(0.0);
    Some((
        dx / distance * strength,
        dy / distance * strength,
        dz / distance * strength,
    ))
}

/// 爆炸破坏 resisted 方块：基岩/屏障/黑曜石/远古残骸/水与岩浆不可破坏。
pub fn is_blast_resistant(registry: &Registry, state_id: u32) -> bool {
    let Some(name) = registry.block_state_name(state_id) else {
        return true;
    };
    let base = name.split('[').next().unwrap_or(name);
    matches!(
        base,
        "minecraft:bedrock"
            | "minecraft:barrier"
            | "minecraft:structure_void"
            | "minecraft:obsidian"
            | "minecraft:crying_obsidian"
            | "minecraft:ancient_debris"
            | "minecraft:water"
            | "minecraft:lava"
            | "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
    )
}

/// 球体范围内按距中心由近及远枚举候选破坏坐标。
pub fn blast_offsets(radius: f64) -> Vec<(i32, i32, i32)> {
    let r = radius.ceil() as i32;
    let mut out = Vec::new();
    for dx in -r..=r {
        for dy in -r..=r {
            for dz in -r..=r {
                let d = (dx * dx + dy * dy + dz * dz) as f64;
                if d <= radius * radius {
                    out.push((dx, dy, dz));
                }
            }
        }
    }
    out.sort_by_key(|(dx, dy, dz)| dx * dx + dy * dy + dz * dz);
    out
}

/// 距离衰减爆炸伤害（中心最高 `MAX_EXPLOSION_DAMAGE`，边缘 0）。
pub fn explosion_damage(distance: f64, radius: f64) -> f32 {
    if distance >= radius || radius <= 0.0 {
        return 0.0;
    }
    (MAX_EXPLOSION_DAMAGE * (1.0 - (distance / radius) as f32)).max(0.5)
}

/// 引燃 TNT 实体的稳定 UUID（与实体 ID 一一对应）。
pub fn primed_tnt_uuid(entity_id: i32) -> [u8; 16] {
    let mut bytes = [0u8; 16];
    bytes[..4].copy_from_slice(&entity_id.to_be_bytes());
    bytes[4..8].copy_from_slice(&0x1D0F_1E1B_u32.to_be_bytes());
    bytes[15] = 0x02;
    bytes
}

/// `ClientboundSetEntityDataPacket`：写入 `DATA_FUSE_ID` 与 `DATA_BLOCK_STATE_ID`。
pub fn primed_tnt_data_payload(entity_id: i32, fuse_ticks: u32) -> Vec<u8> {
    let mut fuse = Vec::with_capacity(4);
    write_varint(&mut fuse, fuse_ticks.min(i32::MAX as u32) as i32);
    let mut state = Vec::with_capacity(4);
    write_varint(&mut state, TNT_DEFAULT_BLOCK_STATE_ID as i32);
    set_entity_data_payload(
        entity_id,
        &[
            (PRIMED_TNT_DATA_FUSE_ID, ENTITY_DATA_INT, fuse),
            (
                PRIMED_TNT_DATA_BLOCK_STATE_ID,
                ENTITY_DATA_BLOCK_STATE,
                state,
            ),
        ],
    )
}

/// 点燃 TNT 的客户端可见帧：`add_entity`（`PrimedTnt`）+ `set_entity_data`（引信/方块状态）
/// + `sound`（`minecraft:entity.tnt.primed`）。
pub fn primed_tnt_spawn_frames(
    entity_id: i32,
    x: i32,
    y: i32,
    z: i32,
    fuse_ticks: u32,
) -> Vec<(&'static str, Vec<u8>)> {
    let center = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
    vec![
        (
            PACKET_ADD_ENTITY,
            add_entity_payload(
                entity_id,
                &primed_tnt_uuid(entity_id),
                ENTITY_PRIMED_TNT,
                center.0,
                center.1,
                center.2,
                0.0,
                0.0,
                0.0,
            ),
        ),
        (
            PACKET_SET_ENTITY_DATA,
            primed_tnt_data_payload(entity_id, fuse_ticks),
        ),
        sound_frame(
            SOUND_TNT_PRIMED,
            SOURCE_BLOCK,
            center,
            1.0,
            1.0,
            crate::codec::pack_block_pos(x, y, z),
        ),
    ]
}

/// 26.4.1 `ClientboundExplodePacket` 官方线格式：
/// `Vec3 center(f64×3)` + `f32 radius` + `i32 blockCount` +
/// `Optional<ParticleOptions>` (bool+VarInt particle) +
/// `Optional<Holder<SoundEvent>>` (bool+direct holder) +
/// `WeightedList<ExplosionParticleInfo>` (VarInt count + 每项 particle/scaling/speed/weight)。
/// 音效由同批 `PACKET_SOUND` 帧单独播放，避免重复。
/// 原版 `PrimedTnt.explode` 以实体 `getY(0.0625)` 为爆炸中心，半径 `4.0 × 0.85 = 3.4`。
pub fn explosion_payload(x: i32, y: i32, z: i32, radius: f32, block_count: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    for coord in [
        x as f64 + 0.5,
        y as f64 + 0.5 + PRIMED_TNT_EXPLOSION_Y_OFFSET,
        z as f64 + 0.5,
    ] {
        out.extend_from_slice(&coord.to_bits().to_be_bytes());
    }
    out.extend_from_slice(&radius.to_bits().to_be_bytes());
    out.extend_from_slice(&block_count.max(0).to_be_bytes());
    out.push(1); // explosionParticle = Some
    write_varint(&mut out, PARTICLE_EXPLOSION);
    out.push(0); // explosionSound = None（由 PACKET_SOUND 帧播放）
    write_varint(&mut out, 1); // blockParticles 条目数
    write_varint(&mut out, PARTICLE_EXPLOSION_EMITTER);
    out.extend_from_slice(&1.0_f32.to_bits().to_be_bytes()); // scaling
    out.extend_from_slice(&0.5_f32.to_bits().to_be_bytes()); // speed
    write_varint(&mut out, 1); // weight
    out
}

/// 爆炸的客户端可见帧：`explode`（爆炸粒子/冲击波）+ `sound`（`minecraft:entity.generic.explode`）。
pub fn explosion_visual_frames(x: i32, y: i32, z: i32) -> Vec<(&'static str, Vec<u8>)> {
    explosion_visual_frames_with_count(x, y, z, blast_offsets(EXPLOSION_RADIUS).len() as i32)
}

/// 带真实破坏方块计数的爆炸可见帧（`ClientboundExplodePacket.blockCount`）。
pub fn explosion_visual_frames_with_count(
    x: i32,
    y: i32,
    z: i32,
    block_count: i32,
) -> Vec<(&'static str, Vec<u8>)> {
    let center = (x as f64 + 0.5, y as f64 + 0.5, z as f64 + 0.5);
    vec![
        (
            PACKET_EXPLODE,
            explosion_payload(x, y, z, EXPLOSION_RADIUS as f32, block_count),
        ),
        sound_frame(
            SOUND_GENERIC_EXPLODE,
            SOURCE_BLOCK,
            center,
            4.0,
            1.0,
            crate::codec::pack_block_pos(x, y, z),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blast_offsets_are_sorted_and_respect_radius() {
        let offsets = blast_offsets(EXPLOSION_RADIUS);
        assert!(offsets.len() > 100);
        assert_eq!(offsets[0], (0, 0, 0));
        assert!(offsets
            .iter()
            .all(|(dx, dy, dz)| (dx * dx + dy * dy + dz * dz) as f64 <= EXPLOSION_RADIUS.powi(2)));
        assert!(offsets.windows(2).all(|w| {
            let a = w[0].0 * w[0].0 + w[0].1 * w[0].1 + w[0].2 * w[0].2;
            let b = w[1].0 * w[1].0 + w[1].1 * w[1].1 + w[1].2 * w[1].2;
            a <= b
        }));
    }

    #[test]
    fn explosion_damage_decays_with_distance_and_resistance_filters() {
        assert_eq!(explosion_damage(0.0, EXPLOSION_RADIUS), 8.0);
        assert_eq!(explosion_damage(3.4, EXPLOSION_RADIUS), 0.0);
        assert!(explosion_damage(3.0, EXPLOSION_RADIUS) > 0.0);
        let registry = Registry::get();
        assert!(is_blast_resistant(
            registry,
            registry.block_state_id("minecraft:bedrock").unwrap()
        ));
        assert!(!is_blast_resistant(
            registry,
            registry.block_state_id("minecraft:stone").unwrap()
        ));
    }

    #[test]
    fn primed_tnt_and_explosion_frames_use_verified_779_packet_ids() {
        use qexed_packet_id_table::{Direction, Stage, protocol_id_of_packet};

        let frames = primed_tnt_spawn_frames(0x7000_0001, 8, 64, 8, FUSE_TICKS as u32);
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].0, PACKET_ADD_ENTITY);
        assert_eq!(frames[1].0, PACKET_SET_ENTITY_DATA);
        assert_eq!(frames[2].0, crate::codec::PACKET_SOUND);
        assert_eq!(
            protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, PACKET_ADD_ENTITY),
            Some(1)
        );
        assert_eq!(
            protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, PACKET_SET_ENTITY_DATA),
            Some(102)
        );
        assert_eq!(
            protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, crate::codec::PACKET_SOUND),
            Some(120)
        );
        assert_eq!(
            Registry::get().entity_type_id(PRIMED_TNT_ENTITY_TYPE),
            Some(ENTITY_PRIMED_TNT)
        );
        assert_eq!(FUSE_TICKS, 80); // 原版 PrimedTnt.DEFAULT_FUSE_TIME = 80
        assert_eq!(EXPLOSION_RADIUS, 3.4); // 原版 TNT power 4 → 半径 4 × 0.85 = 3.4

        // ClientboundAddEntityPacket：id VarInt + uuid 16 + type VarInt + 3×f64 + LP Vec3 + 3×u8 + data VarInt
        let p = &frames[0].1;
        let mut idx = 0;
        assert_eq!(crate::codec::read_varint(p, &mut idx), Some(0x7000_0001));
        assert_eq!(&p[idx..idx + 16], &primed_tnt_uuid(0x7000_0001));
        idx += 16;
        assert_eq!(crate::codec::read_varint(p, &mut idx), Some(ENTITY_PRIMED_TNT));
        assert_eq!(crate::codec::read_f64_be(p, &mut idx), Some(8.5));
        assert_eq!(crate::codec::read_f64_be(p, &mut idx), Some(64.5));
        assert_eq!(crate::codec::read_f64_be(p, &mut idx), Some(8.5));
        assert_eq!(crate::codec::read_u8(p, &mut idx), Some(0)); // movement Vec3(0)
        assert_eq!(crate::codec::read_u8(p, &mut idx), Some(0)); // pitch
        assert_eq!(crate::codec::read_u8(p, &mut idx), Some(0)); // yaw
        assert_eq!(crate::codec::read_u8(p, &mut idx), Some(0)); // head yaw
        assert_eq!(crate::codec::read_varint(p, &mut idx), Some(0)); // data
        assert_eq!(p.len(), idx);

        // ClientboundSetEntityDataPacket：DATA_FUSE_ID=8 (INT/VarInt 80) + DATA_BLOCK_STATE_ID=9 (BLOCK_STATE/VarInt 3834)
        let d = &frames[1].1;
        let mut idx = 0;
        assert_eq!(crate::codec::read_varint(d, &mut idx), Some(0x7000_0001));
        assert_eq!(crate::codec::read_u8(d, &mut idx), Some(PRIMED_TNT_DATA_FUSE_ID));
        assert_eq!(crate::codec::read_varint(d, &mut idx), Some(ENTITY_DATA_INT));
        assert_eq!(crate::codec::read_varint(d, &mut idx), Some(FUSE_TICKS as i32));
        assert_eq!(crate::codec::read_u8(d, &mut idx), Some(PRIMED_TNT_DATA_BLOCK_STATE_ID));
        assert_eq!(crate::codec::read_varint(d, &mut idx), Some(ENTITY_DATA_BLOCK_STATE));
        assert_eq!(crate::codec::read_varint(d, &mut idx), Some(TNT_DEFAULT_BLOCK_STATE_ID as i32));
        assert_eq!(crate::codec::read_u8(d, &mut idx), Some(0xff));
        assert_eq!(d.len(), idx);
        assert_eq!(
            Registry::get().block_state_name(TNT_DEFAULT_BLOCK_STATE_ID),
            Some(TNT_STABLE_STATE)
        );

        // ClientboundSoundPacket：direct holder "minecraft:entity.tnt.primed" + BLOCKS(4) + 位置×8 + volume + pitch + seed
        let s = &frames[2].1;
        let mut idx = 0;
        assert_eq!(crate::codec::read_varint(s, &mut idx), Some(0));
        assert_eq!(crate::codec::read_string(s, &mut idx).as_deref(), Some(SOUND_TNT_PRIMED));
        assert_eq!(crate::codec::read_u8(s, &mut idx), Some(0)); // fixedRange = None
        assert_eq!(crate::codec::read_varint(s, &mut idx), Some(SOURCE_BLOCK));
        let read_i32 = |p: &[u8], idx: &mut usize| {
            let v = i32::from_be_bytes(p[*idx..*idx + 4].try_into().unwrap());
            *idx += 4;
            v
        };
        assert_eq!(read_i32(s, &mut idx), 68); // 8.5 × 8
        assert_eq!(read_i32(s, &mut idx), 516); // 64.5 × 8
        assert_eq!(read_i32(s, &mut idx), 68);
        assert_eq!(crate::codec::read_f32_be(s, &mut idx), Some(1.0));
        assert_eq!(crate::codec::read_f32_be(s, &mut idx), Some(1.0));
        assert_eq!(s.len(), idx + 8);

        let visual = explosion_visual_frames(8, 64, 8);
        assert_eq!(visual.len(), 2);
        assert_eq!(visual[0].0, PACKET_EXPLODE);
        assert_eq!(visual[1].0, crate::codec::PACKET_SOUND);
        assert_eq!(
            protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, PACKET_EXPLODE),
            Some(37)
        );
        // ClientboundExplodePacket 官方布局逐字段校验。
        let payload = &visual[0].1;
        let mut idx = 0;
        assert_eq!(crate::codec::read_f64_be(payload, &mut idx), Some(8.5));
        assert_eq!(crate::codec::read_f64_be(payload, &mut idx), Some(64.5625));
        assert_eq!(crate::codec::read_f64_be(payload, &mut idx), Some(8.5));
        assert_eq!(crate::codec::read_f32_be(payload, &mut idx), Some(EXPLOSION_RADIUS as f32));
        assert_eq!(read_i32(payload, &mut idx), 171); // 半径 3.4 内 171 个整数偏移
        assert_eq!(crate::codec::read_u8(payload, &mut idx), Some(1)); // explosionParticle = Some
        assert_eq!(crate::codec::read_varint(payload, &mut idx), Some(PARTICLE_EXPLOSION));
        assert_eq!(crate::codec::read_u8(payload, &mut idx), Some(0)); // explosionSound = None
        assert_eq!(crate::codec::read_varint(payload, &mut idx), Some(1)); // blockParticles 条目数
        assert_eq!(crate::codec::read_varint(payload, &mut idx), Some(PARTICLE_EXPLOSION_EMITTER));
        assert_eq!(crate::codec::read_f32_be(payload, &mut idx), Some(1.0)); // scaling
        assert_eq!(crate::codec::read_f32_be(payload, &mut idx), Some(0.5)); // speed
        assert_eq!(crate::codec::read_varint(payload, &mut idx), Some(1)); // weight
        assert_eq!(payload.len(), idx);

        // 客户端按 DATA_FUSE_ID=8（INT/VarInt）递减值驱动引燃 TNT 闪烁与膨胀。

        // 爆炸音效：minecraft:entity.generic.explode，体积 4.0（与客户端 handleExplosion 一致）。
        let s = &visual[1].1;
        let mut idx = 0;
        assert_eq!(crate::codec::read_varint(s, &mut idx), Some(0));
        assert_eq!(crate::codec::read_string(s, &mut idx).as_deref(), Some(SOUND_GENERIC_EXPLODE));
        assert_eq!(crate::codec::read_u8(s, &mut idx), Some(0));
        assert_eq!(crate::codec::read_varint(s, &mut idx), Some(SOURCE_BLOCK));
        assert_eq!(read_i32(s, &mut idx), 68);
        assert_eq!(read_i32(s, &mut idx), 516);
        assert_eq!(read_i32(s, &mut idx), 68);
        assert_eq!(crate::codec::read_f32_be(s, &mut idx), Some(4.0));
        assert_eq!(crate::codec::read_f32_be(s, &mut idx), Some(1.0));
        assert_eq!(s.len(), idx + 8);
    }

    #[test]
    fn primed_tnt_fuse_data_decrements_from_80_to_1_and_explosion_center_offset() {
        assert_eq!(FUSE_TICKS, 80);
        for fuse in [80_u32, 79, 40, 1] {
            let payload = primed_tnt_data_payload(0x7800_0007, fuse);
            let mut idx = 0;
            assert_eq!(crate::codec::read_varint(&payload, &mut idx), Some(0x7800_0007));
            assert_eq!(crate::codec::read_u8(&payload, &mut idx), Some(PRIMED_TNT_DATA_FUSE_ID));
            assert_eq!(crate::codec::read_varint(&payload, &mut idx), Some(ENTITY_DATA_INT));
            assert_eq!(crate::codec::read_varint(&payload, &mut idx), Some(fuse as i32));
            assert_eq!(crate::codec::read_u8(&payload, &mut idx), Some(PRIMED_TNT_DATA_BLOCK_STATE_ID));
            assert_eq!(crate::codec::read_varint(&payload, &mut idx), Some(ENTITY_DATA_BLOCK_STATE));
            assert_eq!(crate::codec::read_varint(&payload, &mut idx), Some(TNT_DEFAULT_BLOCK_STATE_ID as i32));
            assert_eq!(crate::codec::read_u8(&payload, &mut idx), Some(0xff));
            assert_eq!(payload.len(), idx);
        }
        let payload = explosion_payload(3, 70, -5, EXPLOSION_RADIUS as f32, 42);
        let mut idx = 0;
        assert_eq!(crate::codec::read_f64_be(&payload, &mut idx), Some(3.5));
        assert_eq!(crate::codec::read_f64_be(&payload, &mut idx), Some(70.5625));
        assert_eq!(crate::codec::read_f64_be(&payload, &mut idx), Some(-4.5));
        assert_eq!(crate::codec::read_f32_be(&payload, &mut idx), Some(3.4));
        assert_eq!(i32::from_be_bytes(payload[idx..idx + 4].try_into().unwrap()), 42);
    }

    #[test]
    fn stacked_primed_tnt_gets_upward_explosion_knockback() {
        // 下方 TNT 在 (8,64,8)，原版 explode 中心 = position + 0.0625；
        // 上方 TNT 在 (8,65,8)，entity.position() = (8.5, 65.5, 8.5)。
        let center = (8.5, 64.5 + PRIMED_TNT_EXPLOSION_Y_OFFSET, 8.5);
        let upper = (8.5, 65.5, 8.5);
        let push = explosion_entity_knockback(center, upper, EXPLOSION_RADIUS, 1.0).unwrap();
        let expected = 1.0 - 0.9375 / (EXPLOSION_RADIUS * 2.0);
        assert_eq!(push.0, 0.0);
        assert_eq!(push.2, 0.0);
        assert!((push.1 - expected).abs() < 1e-12, "push={push:?}");
        assert!(push.1 > 0.8);
        // 超出 radius*2 = 6.8 不受推动；遮挡 seenPercent=0 无推动；零差向量无推动。
        assert_eq!(
            explosion_entity_knockback(center, (8.5, 72.0, 8.5), EXPLOSION_RADIUS, 1.0),
            None
        );
        assert_eq!(
            explosion_entity_knockback(center, upper, EXPLOSION_RADIUS, 0.0),
            None
        );
        assert_eq!(
            explosion_entity_knockback(center, center, EXPLOSION_RADIUS, 1.0),
            Some((0.0, 0.0, 0.0))
        );
    }

    #[test]
    fn vanilla_blast_radius_offsets_damage_and_resistance() {
        let offsets = blast_offsets(EXPLOSION_RADIUS);
        assert_eq!(offsets.len(), 171);
        assert_eq!(offsets[0], (0, 0, 0));
        // dx²+dy²+dz² <= 3.4² = 11.56 → 最大平方和 11。
        assert!(offsets.contains(&(3, 1, 1))); // 9+1+1 = 11
        assert!(offsets.contains(&(0, 0, 3))); // 9
        assert!(!offsets.contains(&(2, 2, 2))); // 12 > 11.56
        assert!(!offsets.contains(&(3, 2, 0))); // 13 > 11.56
        assert!(offsets
            .windows(2)
            .all(|w| (w[0].0 * w[0].0 + w[0].1 * w[0].1 + w[0].2 * w[0].2)
                <= (w[1].0 * w[1].0 + w[1].1 * w[1].1 + w[1].2 * w[1].2)));
        // 原版 TNT 最大伤害 8 点（简单难度外按距离线性衰减）。
        assert_eq!(explosion_damage(0.0, EXPLOSION_RADIUS), MAX_EXPLOSION_DAMAGE);
        assert_eq!(explosion_damage(EXPLOSION_RADIUS, EXPLOSION_RADIUS), 0.0);
        assert!(explosion_damage(1.0, EXPLOSION_RADIUS) > explosion_damage(2.0, EXPLOSION_RADIUS));
        let registry = Registry::get();
        for blast_proof in [
            "minecraft:bedrock",
            "minecraft:obsidian",
            "minecraft:crying_obsidian",
            "minecraft:ancient_debris",
            "minecraft:water[level=0]",
            "minecraft:barrier[waterlogged=false]",
        ] {
            assert!(
                is_blast_resistant(registry, registry.block_state_id(blast_proof).unwrap()),
                "{blast_proof} must resist TNT"
            );
        }
        for breakable in ["minecraft:stone", "minecraft:dirt", "minecraft:oak_planks"] {
            assert!(
                !is_blast_resistant(registry, registry.block_state_id(breakable).unwrap()),
                "{breakable} must be destroyed by TNT"
            );
        }
    }
}
