//! Vanilla 26.4.1 (protocol 779) block interaction, container, entity,
//! destruction and fluid behaviour for all 1311 `BlockKind`s.
//!
//! Sources (offline, read-only):
//! - `joined-26.4.1.jar`: `net/minecraft/world/level/block/*Block.class`
//!   (`useItemOn`, `useWithoutItem`, `getMenuProvider`, `playerWillDestroy`,
//!   `getCloneItemStack`, `entityInside`, `stepOn`, `fallOn`, `onProjectileHit`,
//!   `onExplosionHit`, `getFluidState`, `canPlaceLiquid`, `placeLiquid`).
//! - English Wiki ZIM `minecraft.wiki_en_all_full_2026-11.zim` and Chinese Wiki
//!   ZIM `zh.minecraft.wiki_zh_all_2026-03.zim`.
//! - Generated static facts in `crate::generated::779::{registry,states,props,meta,tags}`.
//!
//! This crate is standalone: hooks return structured data and never mutate a
//! world on their own, so hosts own inventories, NBT and entity physics.

mod classify;
mod destroy;
mod entity;
mod fluid;
mod outcome;
mod use_behavior;

pub use classify::{ALL_FAMILIES, FAMILY_COUNT, InteractionFamily, family, is_waterloggable_kind};
pub use destroy::{
    clone_item_stack, default_drop_for_kind, has_menu, player_will_destroy,
    player_will_destroy_with_store,
};
pub use entity::{entity_inside, fall_on, on_explosion_hit, on_projectile_hit, step_on};
pub use fluid::{bucket_for_fluid, can_place_liquid, cauldron_liquid, fluid_state, place_liquid};
pub use outcome::{
    CloneOutcome, CompanionDirection, ConsumedItem, ContainerAction, DamageSource, DestroyContext, DestroyOutcome,
    Effect, EntityEffects, ExplosionOutcome, FluidKind, FluidState, GameEvent, HeldItem, Menu,
    MovementKind, PortalKind, ProjectileOutcome, Sound, StateChange, UseOutcome, UseResult,
    const_str_contains, const_str_ends_with, const_str_starts_with, item_by_name,
    item_id_for_block_kind, block_kind_by_item,
};
pub use use_behavior::{
    menu_for_block_entity, menu_provider, menu_provider_for_state, use_item_on, use_without_item,
};

use crate::generated::{BLOCK_COUNT, BlockKind};
use crate::generated::states::BlockState;
use crate::traits::{BlockWorldView, UseContext};

/// Iterates all 1311 `BlockKind` discriminants (in official registry order).
fn all_kinds() -> impl Iterator<Item = BlockKind> {
    (0..BLOCK_COUNT as u16).map(|raw| {
        crate::generated::kind_of(crate::generated::BLOCK_FIRST_STATE[raw as usize])
    })
}

/// Deterministic smoke check calling every interaction entrypoint for every
/// `BlockKind` (first state, plus selected alternate states) and asserting that
/// no kind is left `Unclassified`. Hosts can call this in their own test suites.
pub fn validate_all_kinds<W: BlockWorldView>(world: &W, pos: (i32, i32, i32)) {
    let ctx = UseContext { hand: 0, hit_face: crate::generated::Facing::North, sneaking: false };
    let destroy_ctx = DestroyContext::default();
    for kind in all_kinds() {
        let state = BlockState(kind.first_state_id());
        assert_ne!(family(kind), InteractionFamily::Unclassified, "{kind:?}");
        let _ = use_without_item(state, world, pos, &ctx);
        let _ = use_item_on(state, world, pos, &ctx, HeldItem::EMPTY);
        let _ = menu_provider(kind);
        let _ = player_will_destroy(state, world, pos, &destroy_ctx);
        let _ = clone_item_stack(state, world, pos);
        let _ = entity_inside(state, world, pos);
        let _ = step_on(state, world, pos, false);
        let _ = fall_on(state, world, pos, 3.0);
        let _ = on_projectile_hit(state, world, pos, crate::generated::Facing::North, true);
        let _ = on_explosion_hit(state, world, pos, true);
        let _ = fluid_state(state);
        let _ = can_place_liquid(state, FluidKind::Water);
        let _ = place_liquid(state, world, pos, FluidKind::Water, true, crate::traits::UpdateFlags::ALL);
    }
}

/// Returns `true` if every one of the 1311 kinds has a non-`Unclassified`
/// family. Exposed for compile-time-free runtime assertions.
pub fn all_kinds_classified() -> bool {
    all_kinds().all(|kind| family(kind) != InteractionFamily::Unclassified)
}

/// Count of kinds classified into each family (index = family discriminant).
pub fn family_histogram() -> [u32; FAMILY_COUNT] {
    let mut out = [0u32; FAMILY_COUNT];
    for kind in all_kinds() {
        out[family(kind) as usize] += 1;
    }
    out
}

// ============================================================================
// 未精确建模 / 近似处理的族（如实列出，不伪装完整）
// ============================================================================
// 1. 依赖玩家能力、坐标命中向量或运行时 NBT 的判定在本层以结构化结果委托给宿主：
//    - CommandBlock / StructureBlock / Jigsaw / TestBlock：菜单统一为 Generic9x3，
//      实际权限（mayBuild / creative）由宿主判定。
//    - ChiseledBookshelf / Shelf：准确槽位需要 BlockHitResult 的局部命中坐标，
//      本层用 `UseContext.hit_face` 近似槽位。
//    - FenceGate 打开时的旋转需要玩家朝向；本层用 `UseContext.hit_face` 近似。
//    - Beehive 的蜜等级、DecoratedPot 的陶片、CopperGolemStatue 的姿势、
//      Lectern 的书、Jukebox 的唱片内容由宿主 `BlockEntityStore` 携带。
// 2. Weathering / waxing 以 `UseOutcome.replacement_kind` 表达目标 `BlockKind`，
//    但铜锈逐阶段剥落与全部铜变体的精确组合仍需宿主补全；床的入睡/重生点由
//    原版 `BedItem.useOn` 触发（方块侧仅给出 `Effect::SetRespawnPoint` 契约）。
// 3. 生物/实体类型相关的分支（蜘蛛网对织网效果、甜浆果对狐狸/蜜蜂免疫、
//    细雪对皮革靴/保暖效果、紫颂花/紫颂果瞬移、末影珍珠、仙人掌对矿车/掉落物、
//    海龟蛋孵化计数、幽匿尖啸器蓄力、目标方块命中统计）只返回效果标记，
//    实体种类过滤由宿主执行。
// 4. 熔岩/水流动传播、气泡柱上方水源检查、炼药锅装液与染色级别、漏斗物品传输、
//    发射器/投掷器物品选择属于世界模拟，本层仅给出状态/效果契约。
// 5. 26.4.1 注册表 1311 个方块中不存在「铜喇叭」「贝壳」方块（它们是物品或
//    其他版本内容），因此无对应 BlockKind 分类。
// ============================================================================
