//! 26.4.1 实体音效映射与帧构造（对齐官方字节码 / 数据驱动 sound set）。
//!
//! 依据：
//! - `LivingEntity.hurtServer`：非致命伤害调用 `playHurtSound`（`getHurtSound` + `getSoundVolume`
//!   + `getVoicePitch`），致命伤害调用 `makeSound(getDeathSound())` 后 `die()` 广播实体事件 3。
//! - `LivingEntity.getVoicePitch`：`1.0 + (rand - rand) * 0.2`（0.8..1.2）；`Player.getVoicePitch`
//!   固定 1.0，`Player.getSoundSource` 为 `PLAYERS(7)`。
//! - `LivingEntity.getSoundSource` 默认 `NEUTRAL(6)`；`Monster` 覆写为 `HOSTILE(5)`；
//!   `Player` 覆写为 `PLAYERS(7)`；`Wolf.getSoundVolume` = 0.4；`AbstractCubeMob.getSoundVolume`
//!   = 0.4 × size。
//! - 牛/鸡/猪/狼的音效经由 26.4.1 数据驱动 `*_sound_variant` 注册表（默认 `classic`）提供，
//!   其余生物由各自 `getHurtSound`/`getDeathSound` 返回对应 `SoundEvents` 常量。
//! - `Player.attack`：`PLAYER_ATTACK_STRONG/WEAK/CRIT/SWEEP/KNOCKBACK/NODAMAGE` 均为服务端
//!   `Level.playSound(null, x, y, z, sound, PLAYERS)`（volume 1.0 / pitch 1.0），声源 `PLAYERS(7)`。

use qexed_entity::EntityTypeFacts;

use crate::sound::sound_frame;
use crate::spawning::{
    ENTITY_CHICKEN, ENTITY_COW, ENTITY_CREEPER, ENTITY_DROWNED, ENTITY_ENDERMAN, ENTITY_GOAT,
    ENTITY_HORSE, ENTITY_HUSK, ENTITY_PIG, ENTITY_RABBIT, ENTITY_SHEEP, ENTITY_SKELETON,
    ENTITY_SLIME, ENTITY_SPIDER, ENTITY_STRAY, ENTITY_WOLF, ENTITY_ZOMBIE,
};
use crate::world::ReplyFrames;

/// 26.4.1 `SoundSource` 枚举序号（`MASTER=0 … UI=10`）。
pub const SOURCE_MASTER: i32 = 0;
pub const SOURCE_MUSIC: i32 = 1;
pub const SOURCE_RECORDS: i32 = 2;
pub const SOURCE_WEATHER: i32 = 3;
pub const SOURCE_BLOCKS: i32 = 4;
pub const SOURCE_HOSTILE: i32 = 5;
pub const SOURCE_NEUTRAL: i32 = 6;
pub const SOURCE_PLAYERS: i32 = 7;
pub const SOURCE_AMBIENT: i32 = 8;
pub const SOURCE_VOICE: i32 = 9;
pub const SOURCE_UI: i32 = 10;

pub const SOUND_GENERIC_HURT: &str = "minecraft:entity.generic.hurt";
pub const SOUND_GENERIC_DEATH: &str = "minecraft:entity.generic.death";

pub const SOUND_PLAYER_HURT: &str = "minecraft:entity.player.hurt";
pub const SOUND_PLAYER_HURT_DROWN: &str = "minecraft:entity.player.hurt_drown";
pub const SOUND_PLAYER_HURT_ON_FIRE: &str = "minecraft:entity.player.hurt_on_fire";
pub const SOUND_PLAYER_HURT_FREEZE: &str = "minecraft:entity.player.hurt_freeze";
pub const SOUND_PLAYER_HURT_SWEET_BERRY_BUSH: &str =
    "minecraft:entity.player.hurt_sweet_berry_bush";
pub const SOUND_PLAYER_DEATH: &str = "minecraft:entity.player.death";

pub const SOUND_PLAYER_ATTACK_STRONG: &str = "minecraft:entity.player.attack.strong";
pub const SOUND_PLAYER_ATTACK_WEAK: &str = "minecraft:entity.player.attack.weak";
pub const SOUND_PLAYER_ATTACK_CRIT: &str = "minecraft:entity.player.attack.crit";
pub const SOUND_PLAYER_ATTACK_SWEEP: &str = "minecraft:entity.player.attack.sweep";
pub const SOUND_PLAYER_ATTACK_KNOCKBACK: &str = "minecraft:entity.player.attack.knockback";
pub const SOUND_PLAYER_ATTACK_NODAMAGE: &str = "minecraft:entity.player.attack.nodamage";

pub const SOUND_GENERIC_BURN: &str = "minecraft:entity.generic.burn";
pub const SOUND_SLIME_ATTACK: &str = "minecraft:entity.slime.attack";

/// 生物 `getHurtSound`/`getDeathSound`/`getSoundVolume`/`getSoundSource` 在 26.4.1 经典成年
/// 变体下的默认绑定（NaturalMob 不保存幼体/音效变体/史莱姆尺寸等状态）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobSoundProfile {
    pub hurt: &'static str,
    pub death: &'static str,
    pub source: i32,
    pub volume: f32,
}

const fn profile(
    hurt: &'static str,
    death: &'static str,
    source: i32,
    volume: f32,
) -> MobSoundProfile {
    MobSoundProfile {
        hurt,
        death,
        source,
        volume,
    }
}

/// 26.4.1 `EntityType` 实体类型 ID → 受伤/死亡音效（全部由 `qexed_entity` 779 注册表提供）。
/// 未在表中列出的实体回退到 `entity.generic.hurt/death`（`NEUTRAL`，volume 1.0）。
/// 声源按 `EntityTypeFacts::is_hostile()` 判定，与 `Monster.getSoundSource() = HOSTILE` 一致。
pub fn mob_sound_profile(entity_type: i32) -> MobSoundProfile {
    let source = sound_source_for(entity_type);
    let sound = |hurt, death| profile(hurt, death, source, 1.0);
    match entity_type {
        // 26.4.1 被动生物（Animal/AgeableMob，默认 NEUTRAL，volume 1.0）。
        ENTITY_CHICKEN => sound("minecraft:entity.chicken.hurt", "minecraft:entity.chicken.death"),
        ENTITY_COW => sound("minecraft:entity.cow.hurt", "minecraft:entity.cow.death"),
        ENTITY_GOAT => sound("minecraft:entity.goat.hurt", "minecraft:entity.goat.death"),
        ENTITY_HORSE => sound("minecraft:entity.horse.hurt", "minecraft:entity.horse.death"),
        ENTITY_PIG => sound("minecraft:entity.pig.hurt", "minecraft:entity.pig.death"),
        ENTITY_RABBIT => sound("minecraft:entity.rabbit.hurt", "minecraft:entity.rabbit.death"),
        ENTITY_SHEEP => sound("minecraft:entity.sheep.hurt", "minecraft:entity.sheep.death"),
        // Wolf.getSoundVolume() = 0.4f。
        ENTITY_WOLF => profile(
            "minecraft:entity.wolf.hurt",
            "minecraft:entity.wolf.death",
            source,
            0.4,
        ),
        // 26.4.1 敌对生物（Monster.getSoundSource() = HOSTILE，volume 1.0）。
        ENTITY_CREEPER => sound("minecraft:entity.creeper.hurt", "minecraft:entity.creeper.death"),
        ENTITY_DROWNED => sound("minecraft:entity.drowned.hurt", "minecraft:entity.drowned.death"),
        ENTITY_ENDERMAN => sound("minecraft:entity.enderman.hurt", "minecraft:entity.enderman.death"),
        ENTITY_HUSK => sound("minecraft:entity.husk.hurt", "minecraft:entity.husk.death"),
        ENTITY_SKELETON => sound("minecraft:entity.skeleton.hurt", "minecraft:entity.skeleton.death"),
        ENTITY_SPIDER => sound("minecraft:entity.spider.hurt", "minecraft:entity.spider.death"),
        ENTITY_STRAY => sound("minecraft:entity.stray.hurt", "minecraft:entity.stray.death"),
        ENTITY_ZOMBIE => sound("minecraft:entity.zombie.hurt", "minecraft:entity.zombie.death"),
        // AbstractCubeMob.getSoundSource() = HOSTILE；getSoundVolume() = 0.4f × size。
        // NaturalMob 未跟踪史莱姆尺寸，按原版常见中型 size=2 取 0.8。
        ENTITY_SLIME => profile(
            "minecraft:entity.slime.hurt",
            "minecraft:entity.slime.death",
            source,
            0.8,
        ),
        _ => profile(SOUND_GENERIC_HURT, SOUND_GENERIC_DEATH, SOURCE_NEUTRAL, 1.0),
    }
}

/// `EntityTypeFacts::is_hostile()` → `LivingEntity.getSoundSource()`（`HOSTILE` / `NEUTRAL`）。
fn sound_source_for(entity_type: i32) -> i32 {
    if u16::try_from(entity_type)
        .ok()
        .and_then(EntityTypeFacts::from_id)
        .is_some_and(EntityTypeFacts::is_hostile)
    {
        SOURCE_HOSTILE
    } else {
        SOURCE_NEUTRAL
    }
}

/// 是否在静态表中拥有专属（非通用回退）生物音效。
pub fn has_specific_mob_sound(entity_type: i32) -> bool {
    let fallback = profile(SOUND_GENERIC_HURT, SOUND_GENERIC_DEATH, SOURCE_NEUTRAL, 1.0);
    let actual = mob_sound_profile(entity_type);
    actual != fallback
}

/// 确定性 `LivingEntity.getVoicePitch()`：`1.0 + (rand - rand) * 0.2`，范围 `[0.8, 1.2)`。
pub fn mob_voice_pitch(seed: i64) -> f32 {
    let mut h = (seed as u64) ^ 0x9E37_79B9_7F4A_7C15;
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    // 使用 16 位定点，确保严格落在 [0.8, 1.2) 内（与 nextFloat 的 [0,1) 语义一致）。
    let unit = (h & 0xFFFF) as f32 / 65536.0;
    0.8 + unit * 0.4
}

/// 生物受伤音效帧（目标实体坐标、对应声源/音量、随机音高 0.8–1.2）。
pub fn mob_hurt_sound_frame(
    entity_type: i32,
    position: (f64, f64, f64),
    seed: i64,
) -> (&'static str, Vec<u8>) {
    let profile = mob_sound_profile(entity_type);
    sound_frame(
        profile.hurt,
        profile.source,
        position,
        profile.volume,
        mob_voice_pitch(seed),
        seed,
    )
}

/// 生物死亡音效帧（对应 `getDeathSound`）。
pub fn mob_death_sound_frame(
    entity_type: i32,
    position: (f64, f64, f64),
    seed: i64,
) -> (&'static str, Vec<u8>) {
    let profile = mob_sound_profile(entity_type);
    sound_frame(
        profile.death,
        profile.source,
        position,
        profile.volume,
        mob_voice_pitch(seed),
        seed,
    )
}

/// 生物受伤/死亡音效帧追加辅助。
pub fn push_mob_hurt_sound(
    frames: &mut ReplyFrames,
    entity_type: i32,
    position: (f64, f64, f64),
    seed: i64,
) {
    frames.push(mob_hurt_sound_frame(entity_type, position, seed));
}

/// 26.4.1 `DamageTypes` 注册表 ID → `DamageEffects.sound()`（玩家受伤音效）。
///
/// 注册表按资源名排序：campfire=3、drown=6、fireball=14、freeze=17、hot_floor=20、
/// in_fire=21、lava=24、on_fire=31、sulfur_cube_hot=42、sweet_berry_bush=43、
/// unattributed_fireball=47。
pub fn player_hurt_sound(damage_type_id: i32) -> &'static str {
    match damage_type_id {
        3 | 14 | 20 | 21 | 24 | 31 | 42 | 47 => SOUND_PLAYER_HURT_ON_FIRE,
        6 => SOUND_PLAYER_HURT_DROWN,
        17 => SOUND_PLAYER_HURT_FREEZE,
        43 => SOUND_PLAYER_HURT_SWEET_BERRY_BUSH,
        _ => SOUND_PLAYER_HURT,
    }
}

/// 玩家受伤音效帧（`Player.getVoicePitch` 固定 1.0，声源 `PLAYERS`，音量 1.0）。
pub fn player_hurt_sound_frame(
    damage_type_id: i32,
    position: (f64, f64, f64),
    seed: i64,
) -> (&'static str, Vec<u8>) {
    sound_frame(
        player_hurt_sound(damage_type_id),
        SOURCE_PLAYERS,
        position,
        1.0,
        1.0,
        seed,
    )
}

/// 玩家死亡音效帧（`SoundEvents.PLAYER_DEATH`，声源 `PLAYERS`，音量/音高 1.0）。
pub fn player_death_sound_frame(
    position: (f64, f64, f64),
    seed: i64,
) -> (&'static str, Vec<u8>) {
    sound_frame(SOUND_PLAYER_DEATH, SOURCE_PLAYERS, position, 1.0, 1.0, seed)
}

/// `Player.attack` / `attackVisualEffects` / `doSweepAttack` 的玩家攻击音效种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerAttackSound {
    Crit,
    Sweep,
    Strong,
    Weak,
    Knockback,
    NoDamage,
}

impl PlayerAttackSound {
    pub fn event(self) -> &'static str {
        match self {
            Self::Crit => SOUND_PLAYER_ATTACK_CRIT,
            Self::Sweep => SOUND_PLAYER_ATTACK_SWEEP,
            Self::Strong => SOUND_PLAYER_ATTACK_STRONG,
            Self::Weak => SOUND_PLAYER_ATTACK_WEAK,
            Self::Knockback => SOUND_PLAYER_ATTACK_KNOCKBACK,
            Self::NoDamage => SOUND_PLAYER_ATTACK_NODAMAGE,
        }
    }
}

/// 玩家攻击音效帧：`Player.playServerSideSound` → volume 1.0 / pitch 1.0 / `PLAYERS`。
pub fn player_attack_sound_frame(
    kind: PlayerAttackSound,
    position: (f64, f64, f64),
    seed: i64,
) -> (&'static str, Vec<u8>) {
    sound_frame(kind.event(), SOURCE_PLAYERS, position, 1.0, 1.0, seed)
}

/// 生物燃烧时 `Entity.lavaHurt` 播放的 `entity.generic.burn`（音量 0.4、音高 2 + rand*0.4）。
pub fn generic_burn_sound_frame(
    source: i32,
    position: (f64, f64, f64),
    seed: i64,
) -> (&'static str, Vec<u8>) {
    let mut h = (seed as u64) ^ 0xD1B5_4A32_D192_ED03;
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    let unit = (h & 0xFFFF) as f32 / 65536.0;
    let pitch = 2.0 + unit * 0.4;
    sound_frame(SOUND_GENERIC_BURN, source, position, 0.4, pitch, seed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{PACKET_SOUND, read_f32_be, read_string, read_varint};
    use crate::spawning::{
        ENTITY_CHICKEN, ENTITY_COW, ENTITY_CREEPER, ENTITY_DROWNED, ENTITY_ENDERMAN,
        ENTITY_GOAT, ENTITY_HORSE, ENTITY_HUSK, ENTITY_PIG, ENTITY_RABBIT, ENTITY_SHEEP,
        ENTITY_SKELETON, ENTITY_SLIME, ENTITY_SPIDER, ENTITY_STRAY, ENTITY_WOLF, ENTITY_ZOMBIE,
        MOB_KINDS,
    };

    fn read_sound_frame(payload: &[u8]) -> (String, i32, (i32, i32, i32), f32, f32) {
        let mut idx = 0;
        assert_eq!(read_varint(payload, &mut idx), Some(0));
        let name = read_string(payload, &mut idx).unwrap();
        assert_eq!(payload[idx], 0); // fixed range None
        idx += 1;
        let source = read_varint(payload, &mut idx).unwrap();
        let x = read_i32_be(payload, &mut idx);
        let y = read_i32_be(payload, &mut idx);
        let z = read_i32_be(payload, &mut idx);
        let volume = read_f32_be(payload, &mut idx).unwrap();
        let pitch = read_f32_be(payload, &mut idx).unwrap();
        let _seed = {
            let v = i64::from_be_bytes(payload[idx..idx + 8].try_into().unwrap());
            idx += 8;
            v
        };
        assert_eq!(payload.len(), idx);
        (name, source, (x, y, z), volume, pitch)
    }

    fn read_i32_be(payload: &[u8], idx: &mut usize) -> i32 {
        let v = i32::from_be_bytes(payload[*idx..*idx + 4].try_into().unwrap());
        *idx += 4;
        v
    }

    #[test]
    fn mob_sound_profiles_cover_all_supported_mobs_and_fallbacks() {
        assert_eq!(mob_sound_profile(ENTITY_COW).hurt, "minecraft:entity.cow.hurt");
        assert_eq!(mob_sound_profile(ENTITY_COW).death, "minecraft:entity.cow.death");
        assert_eq!(mob_sound_profile(ENTITY_COW).source, SOURCE_NEUTRAL);
        assert_eq!(mob_sound_profile(ENTITY_ZOMBIE).hurt, "minecraft:entity.zombie.hurt");
        assert_eq!(mob_sound_profile(ENTITY_ZOMBIE).source, SOURCE_HOSTILE);
        assert_eq!(mob_sound_profile(ENTITY_CREEPER).death, "minecraft:entity.creeper.death");
        assert_eq!(mob_sound_profile(ENTITY_SKELETON).death, "minecraft:entity.skeleton.death");
        assert_eq!(mob_sound_profile(ENTITY_SPIDER).hurt, "minecraft:entity.spider.hurt");
        assert_eq!(mob_sound_profile(ENTITY_ENDERMAN).hurt, "minecraft:entity.enderman.hurt");
        assert_eq!(mob_sound_profile(ENTITY_PIG).hurt, "minecraft:entity.pig.hurt");
        assert_eq!(mob_sound_profile(ENTITY_CHICKEN).death, "minecraft:entity.chicken.death");
        assert_eq!(mob_sound_profile(ENTITY_DROWNED).death, "minecraft:entity.drowned.death");
        assert_eq!(mob_sound_profile(ENTITY_HUSK).hurt, "minecraft:entity.husk.hurt");
        assert_eq!(mob_sound_profile(ENTITY_STRAY).hurt, "minecraft:entity.stray.hurt");
        assert_eq!(mob_sound_profile(ENTITY_SLIME).hurt, "minecraft:entity.slime.hurt");
        assert_eq!(mob_sound_profile(ENTITY_SLIME).source, SOURCE_HOSTILE);
        assert_eq!(mob_sound_profile(ENTITY_WOLF).volume, 0.4);
        assert_eq!(mob_sound_profile(ENTITY_WOLF).hurt, "minecraft:entity.wolf.hurt");
        assert_eq!(mob_sound_profile(ENTITY_SHEEP).hurt, "minecraft:entity.sheep.hurt");
        assert_eq!(mob_sound_profile(ENTITY_GOAT).hurt, "minecraft:entity.goat.hurt");
        assert_eq!(mob_sound_profile(ENTITY_HORSE).hurt, "minecraft:entity.horse.hurt");
        assert_eq!(mob_sound_profile(ENTITY_RABBIT).hurt, "minecraft:entity.rabbit.hurt");
        for (entity_type, ..) in MOB_KINDS {
            assert!(has_specific_mob_sound(entity_type), "missing mapping for {entity_type}");
        }
        let fallback = mob_sound_profile(9999);
        assert_eq!(fallback.hurt, SOUND_GENERIC_HURT);
        assert_eq!(fallback.death, SOUND_GENERIC_DEATH);
        assert_eq!(fallback.source, SOURCE_NEUTRAL);
    }

    #[test]
    fn every_official_entity_type_id_has_non_empty_sound_mapping() {
        let tsv = include_str!("../data/779/entity_types.tsv");
        let mut count = 0;
        for line in tsv.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let mut parts = line.split('\t');
            let id: i32 = parts.next().unwrap().parse().unwrap();
            let p = mob_sound_profile(id);
            assert!(p.hurt.starts_with("minecraft:entity."));
            assert!(p.death.starts_with("minecraft:entity."));
            assert!(matches!(p.source, SOURCE_HOSTILE | SOURCE_NEUTRAL | SOURCE_PLAYERS));
            assert!(p.volume > 0.0);
            count += 1;
        }
        assert!(count >= 150, "entity_types.tsv covers full 26.4.1 registry");
    }

    #[test]
    fn mob_hurt_and_death_frames_match_vanilla_fields() {
        let pos = (8.5, 64.0, 8.5);
        let frame = mob_hurt_sound_frame(ENTITY_COW, pos, 42);
        assert_eq!(frame.0, PACKET_SOUND);
        let (name, source, packed_pos, volume, pitch) = read_sound_frame(&frame.1);
        assert_eq!(name, "minecraft:entity.cow.hurt");
        assert_eq!(source, SOURCE_NEUTRAL);
        assert_eq!(volume, 1.0);
        assert!((0.8..1.2).contains(&pitch));
        assert_eq!(packed_pos, (68, 512, 68));

        let death = mob_death_sound_frame(ENTITY_ZOMBIE, pos, 7);
        let (name, source, _, volume, pitch) = read_sound_frame(&death.1);
        assert_eq!(name, "minecraft:entity.zombie.death");
        assert_eq!(source, SOURCE_HOSTILE);
        assert_eq!(volume, 1.0);
        assert!((0.8..1.2).contains(&pitch));

        let wolf = mob_hurt_sound_frame(ENTITY_WOLF, pos, 1);
        let (name, source, _, volume, _) = read_sound_frame(&wolf.1);
        assert_eq!(name, "minecraft:entity.wolf.hurt");
        assert_eq!(source, SOURCE_NEUTRAL);
        assert_eq!(volume, 0.4);
    }

    #[test]
    fn player_hurt_sounds_follow_damage_effects_and_voice_pitch_is_fixed() {
        assert_eq!(player_hurt_sound(34), SOUND_PLAYER_HURT); // player_attack
        assert_eq!(player_hurt_sound(28), SOUND_PLAYER_HURT); // mob_attack
        assert_eq!(player_hurt_sound(6), SOUND_PLAYER_HURT_DROWN);
        assert_eq!(player_hurt_sound(21), SOUND_PLAYER_HURT_ON_FIRE); // in_fire
        assert_eq!(player_hurt_sound(24), SOUND_PLAYER_HURT_ON_FIRE); // lava
        assert_eq!(player_hurt_sound(17), SOUND_PLAYER_HURT_FREEZE);
        assert_eq!(player_hurt_sound(43), SOUND_PLAYER_HURT_SWEET_BERRY_BUSH);

        let frame = player_hurt_sound_frame(34, (8.5, 64.0, 8.5), 99);
        let (name, source, _, volume, pitch) = read_sound_frame(&frame.1);
        assert_eq!(name, SOUND_PLAYER_HURT);
        assert_eq!(source, SOURCE_PLAYERS);
        assert_eq!(volume, 1.0);
        assert_eq!(pitch, 1.0);
    }

    #[test]
    fn player_attack_sound_frames_use_players_source_and_fixed_pitch() {
        for (kind, expected) in [
            (PlayerAttackSound::Strong, "minecraft:entity.player.attack.strong"),
            (PlayerAttackSound::Weak, "minecraft:entity.player.attack.weak"),
            (PlayerAttackSound::Crit, "minecraft:entity.player.attack.crit"),
            (PlayerAttackSound::Sweep, "minecraft:entity.player.attack.sweep"),
            (PlayerAttackSound::Knockback, "minecraft:entity.player.attack.knockback"),
            (PlayerAttackSound::NoDamage, "minecraft:entity.player.attack.nodamage"),
        ] {
            let frame = player_attack_sound_frame(kind, (8.5, 64.0, 8.5), 5);
            let (name, source, _, volume, pitch) = read_sound_frame(&frame.1);
            assert_eq!(name, expected);
            assert_eq!(source, SOURCE_PLAYERS);
            assert_eq!(volume, 1.0);
            assert_eq!(pitch, 1.0);
        }
    }

    #[test]
    fn deterministic_voice_pitch_stays_in_vanilla_range() {
        for seed in [0, 1, -1, 42, 12345, i64::MIN, i64::MAX] {
            let pitch = mob_voice_pitch(seed);
            assert!((0.8..1.2).contains(&pitch), "pitch {pitch} for seed {seed}");
        }
    }
}
