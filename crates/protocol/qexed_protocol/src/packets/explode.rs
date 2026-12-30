//! `minecraft:explode`：Play / Clientbound。
//!
//! 组合：
//!   - Play / Clientbound：协议 4..779（1.7.2..26.4.1），tier = typed
//!
//! 数据来源：
//! - 协议 4..775（1.7.2–26.1.2）：minecraft-data `protocol.json`（字段解析合并根 types + state types；
//!   包名经 name_bridge_26_1 / context_overrides 桥接；108/316/485/753/754 复用 gen_packet_id_tables.py 的补丁目录）。
//! - 协议 776..779（26.2–26.4.1）：minecraft-data 无字段；默认沿用 775 布局，并按 ViaVersion 26.x 协议代码 +
//!   NeoForge 26.x javadoc + 同形包推理逐包打补丁（**推导，未官方验证**；详见 tools/gen_packets.py 的 PATCHES / OVERRIDE_STRUCTS）。
//! - 字段名 = minecraft-data 字段名的 snake_case；camelCase 等被转换的字段用 `minecraft-data: <原字段名>` 注释保留原名。
//! - 本文件由 `crates/protocol/qexed_protocol/tools/gen_packets.py` 生成，请勿手工编辑。

use qexed_packet::versioned;
use qexed_packet::net_types::VarInt;
use crate::net_md_generated::{MdN0199_vec3f64, MdN0215_particle, MdN0216_itemsoundholder, MdN0218_particle, MdN0225_particle, MdN0232_particle, MdN0239_particle, MdN0246_vec3f, MdN0247_particle, MdN0255_particle, MdN0263_particle, MdN0271_particle, MdN0279_particle, MdN0287_particle, MdN0297_explosionparticleentry, MdN0309_particle, MdN0319_explosionparticleentry, MdN0331_particle, MdN0341_explosionparticleentry, MdP0353, MdS0214};

versioned! {
    // ── Explode：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:explode", stage = Play, direction = Clientbound)]
    pub struct Explode {
        #[packet(version(end = "1.19.2"))]
        x: f32,
        #[packet(version(end = "1.19.2"))]
        y: f32,
        #[packet(version(end = "1.19.2"))]
        z: f32,
        #[packet(version(end = "1.19.2"))]
        radius: f32,
        /// minecraft-data: `affectedBlockOffsets`
        #[packet(version(end = "1.19.2"))]
        affected_block_offsets: Vec<MdS0214>,
        /// minecraft-data: `playerMotionX`
        #[packet(version(end = "1.19.2"))]
        player_motion_x: f32,
        /// minecraft-data: `playerMotionY`
        #[packet(version(end = "1.19.2"))]
        player_motion_y: f32,
        /// minecraft-data: `playerMotionZ`
        #[packet(version(end = "1.19.2"))]
        player_motion_z: f32,
        /// 同一 wire 槽位的另一版本段声明（原名 `x`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.3", end = "1.21.8"))]
        x_v2: f64,
        /// 同一 wire 槽位的另一版本段声明（原名 `y`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.3", end = "1.21.8"))]
        y_v2: f64,
        /// 同一 wire 槽位的另一版本段声明（原名 `z`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.3", end = "1.21.8"))]
        z_v2: f64,
        /// 同一 wire 槽位的另一版本段声明（原名 `radius`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.3", end = "1.21.1"))]
        radius_v2: f32,
        /// minecraft-data: `affectedBlockOffsets`；同一 wire 槽位的另一版本段声明（原名 `affected_block_offsets`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.3", end = "1.21.1"))]
        affected_block_offsets_v2: Vec<MdS0214>,
        /// minecraft-data: `playerMotionX`；同一 wire 槽位的另一版本段声明（原名 `player_motion_x`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.3", end = "1.21.1"))]
        player_motion_x_v2: f32,
        /// minecraft-data: `playerMotionY`；同一 wire 槽位的另一版本段声明（原名 `player_motion_y`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.3", end = "1.21.1"))]
        player_motion_y_v2: f32,
        /// minecraft-data: `playerMotionZ`；同一 wire 槽位的另一版本段声明（原名 `player_motion_z`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.3", end = "1.21.1"))]
        player_motion_z_v2: f32,
        #[packet(version(start = "1.20.3", end = "1.21.1"))]
        block_interaction_type: VarInt,
        #[packet(version(start = "1.20.3", end = "1.20.4"))]
        small_explosion_particle: Box<MdN0215_particle>,
        #[packet(version(start = "1.20.3", end = "1.20.4"))]
        large_explosion_particle: Box<MdN0215_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `sound`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.3", end = "1.20.4"))]
        sound_v2: Box<MdN0216_itemsoundholder>,
        /// 同一 wire 槽位的另一版本段声明（原名 `small_explosion_particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        small_explosion_particle_v2: Box<MdN0218_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `large_explosion_particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        large_explosion_particle_v2: Box<MdN0225_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `sound`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        sound_v3: Box<MdN0216_itemsoundholder>,
        /// 同一 wire 槽位的另一版本段声明（原名 `small_explosion_particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        small_explosion_particle_v3: Box<MdN0232_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `large_explosion_particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        large_explosion_particle_v3: Box<MdN0239_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `sound`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        sound_v4: Box<MdN0216_itemsoundholder>,
        /// minecraft-data: `playerKnockback`；同一 wire 槽位的另一版本段声明（原名 `player_knockback`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        player_knockback_v2: Option<Box<MdN0246_vec3f>>,
        /// minecraft-data: `explosionParticle`；同一 wire 槽位的另一版本段声明（原名 `explosion_particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        explosion_particle_v2: Box<MdN0247_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `sound`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        sound_v5: Box<MdN0216_itemsoundholder>,
        /// minecraft-data: `playerKnockback`；同一 wire 槽位的另一版本段声明（原名 `player_knockback`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.4", end = "1.21.8"))]
        player_knockback_v3: Option<Box<MdN0199_vec3f64>>,
        /// minecraft-data: `explosionParticle`；同一 wire 槽位的另一版本段声明（原名 `explosion_particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        explosion_particle_v3: Box<MdN0255_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `sound`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        sound_v6: Box<MdN0216_itemsoundholder>,
        /// minecraft-data: `explosionParticle`；同一 wire 槽位的另一版本段声明（原名 `explosion_particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        explosion_particle_v4: Box<MdN0263_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `sound`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        sound_v7: Box<MdN0216_itemsoundholder>,
        /// minecraft-data: `explosionParticle`；同一 wire 槽位的另一版本段声明（原名 `explosion_particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        explosion_particle_v5: Box<MdN0271_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `sound`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        sound_v8: Box<MdN0216_itemsoundholder>,
        /// minecraft-data: `explosionParticle`；同一 wire 槽位的另一版本段声明（原名 `explosion_particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        explosion_particle_v6: Box<MdN0279_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `sound`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        sound_v9: Box<MdN0216_itemsoundholder>,
        #[packet(version(start = "1.21.9", end = "26.3.0"))]
        center: Box<MdN0199_vec3f64>,
        /// 同一 wire 槽位的另一版本段声明（原名 `radius`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.9", end = "26.3.0"))]
        radius_v3: f32,
        /// minecraft-data: `blockCount`
        #[packet(version(start = "1.21.9", end = "26.3.0"))]
        block_count: i32,
        /// minecraft-data: `playerKnockback`
        #[packet(version(start = "1.21.9", end = "26.3.0"))]
        player_knockback: Option<Box<MdN0199_vec3f64>>,
        /// minecraft-data: `explosionParticle`；同一 wire 槽位的另一版本段声明（原名 `explosion_particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        explosion_particle_v7: Box<MdN0287_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `sound`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        sound_v10: Box<MdN0216_itemsoundholder>,
        /// minecraft-data: `blockParticles`；同一 wire 槽位的另一版本段声明（原名 `block_particles`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        block_particles_v2: Vec<Box<MdN0297_explosionparticleentry>>,
        /// minecraft-data: `explosionParticle`；同一 wire 槽位的另一版本段声明（原名 `explosion_particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        explosion_particle_v8: Box<MdN0309_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `sound`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        sound_v11: Box<MdN0216_itemsoundholder>,
        /// minecraft-data: `blockParticles`；同一 wire 槽位的另一版本段声明（原名 `block_particles`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        block_particles_v3: Vec<Box<MdN0319_explosionparticleentry>>,
        /// minecraft-data: `explosionParticle`
        #[packet(version(start = "26.1.0", end = "26.3.0"))]
        explosion_particle: Box<MdN0331_particle>,
        #[packet(version(start = "26.1.0", end = "26.3.0"))]
        sound: Box<MdN0216_itemsoundholder>,
        /// minecraft-data: `blockParticles`
        #[packet(version(start = "26.1.0", end = "26.3.0"))]
        block_particles: Vec<Box<MdN0341_explosionparticleentry>>,
        /// 26.4（ViaVersion Protocol26_3To26_4 :172-211 + 26.4.1 官方 ClientboundExplodePacket 字节码）类型化包体（778 为推导）：无 playerKnockback，explosionParticle / explosionSound 改为 bool 前缀 Optional
        #[packet(version(start = "26.4.0"))]
        body: MdP0353,
    }
}
