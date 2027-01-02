//! Read-only bridge between `qexed_block` (F2, generated static tables) and
//! `qexed_world::BlockStates` (F3, `reports/block_states.json`).
//!
//! Phase 0 of the registry consolidation plan
//! (`.opencode/docs/registry_consolidation_plan.md`):
//!
//! - [`verify_registry_alignment`] cross-checks both sources on all 37,840
//!   states (names, ids, default air state, `is_air` semantics). Hard
//!   misalignments return `Err` so CI / debug runs fail loudly.
//! - [`semantic_diffs`] reports allowed *semantic* differences between
//!   `qexed_block::meta(id)` and the F3 physics flags; differences must be
//!   listed, never silently ignored.
//! - The query helpers below are O(1) reads from the static `qexed_block`
//!   tables. They do **not** change any existing code path; new code and
//!   tests may use them ahead of the later migration phases.

use std::sync::OnceLock;

use crate::data::blocks::BlockStates;

/// Default air state id from the generated 779 tables (`BlockState::AIR`).
pub const AIR_STATE_ID: u32 = qexed_block::BlockState::AIR.to_id();

pub const STATE_COUNT: usize = qexed_block::STATE_COUNT;
pub const BLOCK_COUNT: usize = qexed_block::BLOCK_COUNT;

/// Per-state `minecraft:tags/block/air` membership as a bitset (F2 truth).
///
/// `TAG_AIR` lists block *kinds* (`air`, `void_air`, `cave_air`); expanding
/// each kind over `BLOCK_FIRST_STATE..first+count` yields the per-state table.
fn air_bitset() -> &'static [u64; 592] {
    static AIR: OnceLock<[u64; 592]> = OnceLock::new();
    AIR.get_or_init(|| {
        let mut bits = [0u64; 592];
        for kind_u16 in qexed_block::generated::tags::TAG_AIR {
            let kind = qexed_block::BlockKind::from_state_id(u32::from(kind_u16));
            let first = kind.first_state_id();
            let count = u32::from(kind.state_count());
            for id in first..first + count {
                bits[(id / 64) as usize] |= 1u64 << (id % 64);
            }
        }
        bits
    })
}

/// O(1) air check for a vanilla state id (id must be `< STATE_COUNT`).
#[inline]
pub fn is_air_state(id: u32) -> bool {
    let bits = air_bitset();
    let idx = (id / 64) as usize;
    (bits[idx] >> (id % 64)) & 1 == 1
}

/// Default air state id (`0`). Prefer `default_state("minecraft:air")` when a
/// loaded [`BlockStates`] is available; this constant is the fallback.
#[inline]
pub const fn air_state_id() -> u32 {
    AIR_STATE_ID
}

/// `qexed_block::meta(id).light_emission` (static F2 table).
#[inline]
pub fn light_emission(id: u32) -> u8 {
    qexed_block::meta(id).light_emission
}

/// `canOcclude && isShapeFullBlock(occlusionShape)` — excludes glass/leaves etc.
#[inline]
pub fn opaque_full_cube(id: u32) -> bool {
    qexed_block::meta(id).is_opaque_full_cube()
}

/// Static break/harvest facts for a state.
#[inline]
pub fn break_info(id: u32) -> qexed_block::BreakInfo {
    qexed_block::break_info(id)
}

/// Static block-entity kind for the owning block, if any.
#[inline]
pub fn block_entity_kind(id: u32) -> Option<qexed_block::BlockEntityKind> {
    qexed_block::generated::meta::block_entity_kind(qexed_block::generated::registry::kind_of(id))
}

/// Owning block kind for a state id.
#[inline]
pub fn kind_of(id: u32) -> qexed_block::BlockKind {
    qexed_block::generated::registry::kind_of(id)
}

/// Outline/collision shape boxes for a state.
#[inline]
pub fn shape_boxes(id: u32) -> &'static [qexed_block::Aabb] {
    qexed_block::shape_boxes(id)
}

/// Collision shape boxes for a state.
#[inline]
pub fn collision_shape_boxes(id: u32) -> &'static [qexed_block::Aabb] {
    qexed_block::generated::shapes::collision_shape_boxes(id)
}

/// Block->item mapping for the owning block kind, if it has an item form.
#[inline]
pub fn block_item_id(kind: qexed_block::BlockKind) -> Option<u32> {
    kind.item_id()
}

/// Hard alignment check between `qexed_block` (F2) and `states` (F3).
///
/// Fails (with a diff summary) on any of:
/// - `STATE_NAMES` length != 37,840 / `BLOCK_COUNT` != 1,311
/// - `states.max_state_id + 1 != STATE_COUNT` or block count mismatch
/// - any per-id canonical state key mismatch (`STATE_NAMES[id]` vs F3 name +
///   sorted properties)
/// - `BlockState::AIR` != `default_state("minecraft:air")`
/// - any `is_air_state(id)` != `states.is_air(id)` (TAG_AIR vs string match)
pub fn verify_registry_alignment(states: &BlockStates) -> Result<(), String> {
    let mut diffs: Vec<String> = Vec::new();

    if STATE_COUNT != 37_840 {
        diffs.push(format!(
            "qexed_block::STATE_COUNT = {STATE_COUNT}, expected 37840"
        ));
    }
    if BLOCK_COUNT != 1_311 {
        diffs.push(format!(
            "qexed_block::BLOCK_COUNT = {BLOCK_COUNT}, expected 1311"
        ));
    }
    if states.max_state_id as usize + 1 != STATE_COUNT {
        diffs.push(format!(
            "qexed_world max_state_id + 1 = {}, qexed_block STATE_COUNT = {STATE_COUNT}",
            states.max_state_id as usize + 1
        ));
    }
    if states.blocks.len() != BLOCK_COUNT {
        diffs.push(format!(
            "qexed_world block count = {}, qexed_block BLOCK_COUNT = {BLOCK_COUNT}",
            states.blocks.len()
        ));
    }

    match states.default_state("minecraft:air") {
        Some(id) if id == AIR_STATE_ID => {}
        Some(id) => diffs.push(format!(
            "default air state mismatch: qexed_world = {id}, qexed_block AIR = {AIR_STATE_ID}"
        )),
        None => diffs.push("qexed_world has no `minecraft:air` default state".to_string()),
    }

    for id in 0..STATE_COUNT as u32 {
        let block_name = qexed_block::STATE_NAMES[id as usize];
        match states.desc(id) {
            None => diffs.push(format!(
                "state {id}: qexed_world missing, qexed_block = `{block_name}`"
            )),
            Some(desc) => {
                let world_name = desc.canonical_key();
                if world_name != block_name {
                    diffs.push(format!(
                        "state {id}: name mismatch: qexed_world `{world_name}` vs qexed_block `{block_name}`"
                    ));
                }
            }
        }
        if is_air_state(id) != states.is_air(id) {
            diffs.push(format!(
                "state {id}: is_air mismatch: qexed_world = {}, qexed_block TAG_AIR = {} (`{block_name}`)",
                states.is_air(id),
                is_air_state(id)
            ));
        }
    }

    if diffs.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} misalignment diff(s) between qexed_block (F2) and qexed_world BlockStates (F3); first 32:\n{}",
            diffs.len(),
            diffs
                .iter()
                .take(32)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }
}

/// One allowed semantic difference between F2 meta facts and F3 physics flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticDiff {
    pub state_id: u32,
    pub state_name: &'static str,
    /// Which comparison disagreed: `solid`, `replaceable` or `collision_full_cube`.
    pub field: &'static str,
    /// `qexed_block::meta(id)` value.
    pub block_value: bool,
    /// `block_physics.json` flag value.
    pub world_value: bool,
}

/// Cross-checks `qexed_block::meta(id)` against F3 physics flags
/// (bit0 solid, bit1 replaceable, bit4 collisionFullBlock) for all states.
///
/// These are *conceptually different* vanilla predicates and may legitimately
/// disagree (e.g. `isSolid` vs `BlockBehaviour$Properties.solid`); callers
/// must surface the returned list instead of ignoring it.
pub fn semantic_diffs(states: &BlockStates) -> Vec<SemanticDiff> {
    let mut diffs = Vec::new();
    if states.flags.len() != STATE_COUNT {
        return diffs;
    }
    for id in 0..STATE_COUNT as u32 {
        let meta = qexed_block::meta(id);
        let name = qexed_block::STATE_NAMES[id as usize];
        let mut check = |field: &'static str, block_value: bool, world_value: bool| {
            if block_value != world_value {
                diffs.push(SemanticDiff {
                    state_id: id,
                    state_name: name,
                    field,
                    block_value,
                    world_value,
                });
            }
        };
        check("solid", meta.solid, states.is_solid(id));
        check("replaceable", meta.replaceable, states.can_be_replaced(id));
        check(
            "collision_full_cube",
            meta.collision == qexed_block::CollisionKind::FullCube,
            states.collision_full_block(id),
        );
    }
    diffs
}

/// Compact category counts for the semantic diff report (name suffix of the
/// owning block, i.e. the diff "family").
pub fn semantic_diff_families(diffs: &[SemanticDiff]) -> Vec<(String, usize)> {
    let mut families: Vec<(String, usize)> = Vec::new();
    for diff in diffs {
        let base = qexed_block::generated::registry::kind_of(diff.state_id).as_str();
        let entry = format!("{}:{}", diff.field, base);
        match families.iter_mut().find(|(f, _)| *f == entry) {
            Some((_, n)) => *n += 1,
            None => families.push((entry, 1)),
        }
    }
    families.sort();
    families
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundled_states() -> std::sync::Arc<crate::data::VanillaData> {
        crate::data::VanillaData::bundled().expect("bundled vanilla data loads")
    }

    #[test]
    fn qexed_bridge_constants_match_779() {
        assert_eq!(STATE_COUNT, 37_840);
        assert_eq!(BLOCK_COUNT, 1_311);
        assert_eq!(AIR_STATE_ID, 0);
        assert_eq!(air_state_id(), 0);
    }

    #[test]
    fn qexed_bridge_air_matches_string_semantics() {
        let data = bundled_states();
        for id in 0..STATE_COUNT as u32 {
            assert_eq!(
                is_air_state(id),
                data.blocks.is_air(id),
                "is_air mismatch at state {id} (`{}`)",
                qexed_block::STATE_NAMES[id as usize]
            );
        }
        assert!(is_air_state(0), "air itself");
        // TAG_AIR covers exactly air / cave_air / void_air in 779.
        assert_eq!(
            qexed_block::generated::tags::TAG_AIR
                .iter()
                .map(|&k| u32::from(k))
                .collect::<Vec<_>>(),
            vec![0, 894, 895]
        );
    }

    #[test]
    fn qexed_bridge_registry_alignment() {
        let data = bundled_states();
        if let Err(report) = verify_registry_alignment(&data.blocks) {
            panic!("{report}");
        }
    }

    #[test]
    fn qexed_bridge_semantic_diffs_are_listed_not_silent() {
        let data = bundled_states();
        let diffs = semantic_diffs(&data.blocks);
        let solid = diffs.iter().filter(|d| d.field == "solid").count();
        let replaceable = diffs.iter().filter(|d| d.field == "replaceable").count();
        let collision = diffs
            .iter()
            .filter(|d| d.field == "collision_full_cube")
            .count();
        // Snapshot of F2 meta vs F3 block_physics.json disagreements on 779.
        // Both sources are official 26.4.1 data; the disagreements are
        // *conceptual*, not drift:
        // - `solid`: F3 bit0 is vanilla `BlockState.isSolid()` (a per-state
        //   predicate), F2 `meta.solid` is `BlockBehaviour$Properties.solid`
        //   (e.g. stairs/slabs/panes still export isSolid=true per-state).
        // - `collision_full_cube`: F3 bit4 is `isCollisionShapeFullBlock()`,
        //   F2 compares the static collision-shape kind.
        // - `replaceable` agrees on all 37,840 states.
        // Any change to these counts means one of the two sources moved and
        // must be reviewed, never silently accepted.
        assert_eq!(
            (solid, replaceable, collision),
            (3924, 0, 3665),
            "unexpected semantic diffs: {:#?}",
            semantic_diff_families(&diffs)
        );
        assert_eq!(diffs.len(), solid + replaceable + collision);
    }

    #[test]
    fn qexed_bridge_query_adapters_smoke() {
        assert_eq!(light_emission(0), 0);
        assert!(break_info(0).hardness >= 0.0);
        assert!(block_entity_kind(0).is_none());
        assert_eq!(shape_boxes(0).len(), 0, "air has no collision shape");
        assert_eq!(collision_shape_boxes(0).len(), 0);
        assert!(block_item_id(qexed_block::AIR).is_none(), "air has no item");
        assert_eq!(
            block_item_id(qexed_block::BlockKind::Stone),
            Some(1),
            "stone drops its own item id"
        );
        assert!(!opaque_full_cube(0));
        // glass is not an opaque full cube even though it is a full collision cube
        let glass = bundled_states()
            .blocks
            .default_state("minecraft:glass")
            .expect("glass exists");
        assert!(!opaque_full_cube(glass));
    }
}
