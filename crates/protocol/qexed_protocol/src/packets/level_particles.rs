//! `minecraft:level_particles`：Play / Clientbound。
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
use crate::net_md_generated::{MdN0450_particle, MdN0457_particle, MdN0464_particle, MdN0472_particle, MdN0480_particle, MdN0488_particle, MdN0496_particle, MdN0504_particle, MdN0514_particle, MdN0524_particle, MdP0392, MdP0398, MdP0405, MdP0409, MdP0411, MdP0413, MdP0419, MdP0424, MdP0431, MdP0437, MdP0440, MdP0444, MdP0448};

versioned! {
    // ── LevelParticles：Play/Clientbound（tier = typed）──
    #[packet(name = "minecraft:level_particles", stage = Play, direction = Clientbound)]
    pub struct LevelParticles {
        /// minecraft-data: `particleName`
        #[packet(version(end = "1.7.10"))]
        particle_name: String,
        /// 同一 wire 槽位的另一版本段声明（原名 `x`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        x_v2: f32,
        /// 同一 wire 槽位的另一版本段声明（原名 `y`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        y_v2: f32,
        /// 同一 wire 槽位的另一版本段声明（原名 `z`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        z_v2: f32,
        /// minecraft-data: `offsetX`；同一 wire 槽位的另一版本段声明（原名 `offset_x`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        offset_x_v2: f32,
        /// minecraft-data: `offsetY`；同一 wire 槽位的另一版本段声明（原名 `offset_y`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        offset_y_v2: f32,
        /// minecraft-data: `offsetZ`；同一 wire 槽位的另一版本段声明（原名 `offset_z`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(end = "1.7.10"))]
        offset_z_v2: f32,
        /// minecraft-data: `particleData`
        #[packet(version(end = "1.7.10"))]
        particle_data: f32,
        #[packet(version(end = "1.7.10"))]
        particles: i32,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）
        #[packet(version(start = "1.8.0", end = "1.12.2"))]
        body: MdP0392,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.13.0", end = "1.13.1"))]
        body_v2: MdP0398,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.13.2", end = "1.13.2"))]
        body_v3: MdP0405,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.14.0", end = "1.14.4"))]
        body_v4: MdP0409,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.15.0", end = "1.15.2"))]
        body_v5: MdP0411,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.16.0", end = "1.16.5"))]
        body_v6: MdP0413,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.17.0", end = "1.17.1"))]
        body_v7: MdP0419,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.18.0", end = "1.18.2"))]
        body_v8: MdP0424,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.0", end = "1.19.3"))]
        body_v9: MdP0431,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.19.4", end = "1.19.4"))]
        body_v10: MdP0437,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.0", end = "1.20.1"))]
        body_v11: MdP0440,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.2", end = "1.20.2"))]
        body_v12: MdP0444,
        /// 由 tools/md_codegen.py 从 minecraft-data 类型表达式生成的条件字段包体（字段详见 src/net_md_generated.rs）；同一 wire 槽位的另一版本段声明（原名 `body`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.3", end = "1.20.4"))]
        body_v13: MdP0448,
        /// minecraft-data: `longDistance`
        #[packet(version(start = "1.20.5"))]
        long_distance: bool,
        /// 同一 wire 槽位的另一版本段声明（原名 `x`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.21.3"))]
        x_v3: f64,
        /// 同一 wire 槽位的另一版本段声明（原名 `y`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.21.3"))]
        y_v3: f64,
        /// 同一 wire 槽位的另一版本段声明（原名 `z`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.21.3"))]
        z_v3: f64,
        /// minecraft-data: `offsetX`；同一 wire 槽位的另一版本段声明（原名 `offset_x`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.21.3"))]
        offset_x_v3: f32,
        /// minecraft-data: `offsetY`；同一 wire 槽位的另一版本段声明（原名 `offset_y`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.21.3"))]
        offset_y_v3: f32,
        /// minecraft-data: `offsetZ`；同一 wire 槽位的另一版本段声明（原名 `offset_z`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.21.3"))]
        offset_z_v3: f32,
        /// minecraft-data: `velocityOffset`；同一 wire 槽位的另一版本段声明（原名 `velocity_offset`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.21.3"))]
        velocity_offset_v2: f32,
        /// 同一 wire 槽位的另一版本段声明（原名 `amount`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.21.3"))]
        amount_v2: i32,
        /// 同一 wire 槽位的另一版本段声明（原名 `particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.20.5", end = "1.20.6"))]
        particle_v2: Box<MdN0450_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.0", end = "1.21.1"))]
        particle_v3: Box<MdN0457_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.2", end = "1.21.3"))]
        particle_v4: Box<MdN0464_particle>,
        /// minecraft-data: `alwaysShow`
        #[packet(version(start = "1.21.4"))]
        always_show: bool,
        #[packet(version(start = "1.21.4"))]
        x: f64,
        #[packet(version(start = "1.21.4"))]
        y: f64,
        #[packet(version(start = "1.21.4"))]
        z: f64,
        /// minecraft-data: `offsetX`
        #[packet(version(start = "1.21.4"))]
        offset_x: f32,
        /// minecraft-data: `offsetY`
        #[packet(version(start = "1.21.4"))]
        offset_y: f32,
        /// minecraft-data: `offsetZ`
        #[packet(version(start = "1.21.4"))]
        offset_z: f32,
        /// minecraft-data: `velocityOffset`
        #[packet(version(start = "1.21.4"))]
        velocity_offset: f32,
        #[packet(version(start = "1.21.4"))]
        amount: i32,
        /// 同一 wire 槽位的另一版本段声明（原名 `particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.4", end = "1.21.4"))]
        particle_v5: Box<MdN0472_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.5", end = "1.21.5"))]
        particle_v6: Box<MdN0480_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.6", end = "1.21.6"))]
        particle_v7: Box<MdN0488_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.7", end = "1.21.8"))]
        particle_v8: Box<MdN0496_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.9", end = "1.21.10"))]
        particle_v9: Box<MdN0504_particle>,
        /// 同一 wire 槽位的另一版本段声明（原名 `particle`，因不覆盖全部版本而独立命名以满足 versioned! 槽位规则）
        #[packet(version(start = "1.21.11", end = "1.21.11"))]
        particle_v10: Box<MdN0514_particle>,
        #[packet(version(start = "26.1.0"))]
        particle: Box<MdN0524_particle>,
    }
}
