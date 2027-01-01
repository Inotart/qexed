//! Phase-0 read-only cross-check: `qexed_play_world::tools::is_full_cube_block`
//! (hand-maintained heuristic) vs `qexed_block::meta(id).is_opaque_full_cube()`
//! (generated 779 facts) across all 37,840 block states.
//!
//! This test does **not** change any behavior. It snapshots the disagreement
//! list (per base block name) so the conceptual differences — glass / leaves /
//! etc. treated as "full cube" by the heuristic while `is_opaque_full_cube()`
//! additionally requires `canOcclude` — are explicitly listed instead of
//! silently ignored. Future migration phases (registry_consolidation_plan.md
//! 阶段 3) must reconcile each family deliberately.
//!
//! Refresh the snapshot with `QEXED_BLOCK_META_BLESS=1 cargo test -p
//! qexed_play_world --test block_meta_alignment`.

use std::collections::BTreeMap;

const SNAPSHOT_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/block_meta_alignment_snapshot.txt"
);

#[test]
fn block_meta_alignment_snapshot() {
    let registry = qexed_play_world::registry::Registry::get();
    assert_eq!(registry.block_state_count(), 37_840);

    // base name -> (heuristic full-cube, opaque full cube, state count)
    let mut mismatches: BTreeMap<String, (bool, bool, usize)> = BTreeMap::new();
    let mut total_diff_states = 0usize;
    for id in 0..37_840u32 {
        let name = registry
            .block_state_name(id)
            .unwrap_or_else(|| panic!("registry missing state {id}"));
        let base = name.split('[').next().unwrap_or(name).to_string();
        let heuristic = qexed_play_world::tools::is_full_cube_block(&base);
        let opaque = qexed_block::meta(id).is_opaque_full_cube();
        if heuristic != opaque {
            total_diff_states += 1;
            let entry = mismatches.entry(base).or_insert((heuristic, opaque, 0));
            entry.2 += 1;
        }
    }

    let mut snapshot = String::new();
    snapshot.push_str(&format!(
        "# is_full_cube_block vs qexed_block::meta().is_opaque_full_cube() (779, 37840 states)\n\
         # total_diff_states = {total_diff_states}\n\
         # diff_blocks = {}\n\
         # format: <block> heuristic_full_cube=<bool> opaque_full_cube=<bool> states=<n>\n",
        mismatches.len()
    ));
    for (base, (heuristic, opaque, n)) in &mismatches {
        snapshot.push_str(&format!("{base} heuristic_full_cube={heuristic} opaque_full_cube={opaque} states={n}\n"));
    }

    let existing = std::fs::read_to_string(SNAPSHOT_PATH).unwrap_or_default();
    if existing != snapshot {
        if std::env::var_os("QEXED_BLOCK_META_BLESS").is_some() {
            std::fs::write(SNAPSHOT_PATH, &snapshot).expect("write snapshot");
        } else {
            let existing_lines: Vec<&str> = existing.lines().collect();
            let new_lines: Vec<&str> = snapshot.lines().collect();
            panic!(
                "block_meta_alignment snapshot drift ({} diff blocks, {} diff states).\n\
                 Only in current run: {:?}\n\
                 Only in snapshot: {:?}\n\
                 Re-run with QEXED_BLOCK_META_BLESS=1 after reviewing.",
                mismatches.len(),
                total_diff_states,
                new_lines
                    .iter()
                    .filter(|l| !existing_lines.contains(l))
                    .take(40)
                    .collect::<Vec<_>>(),
                existing_lines
                    .iter()
                    .filter(|l| !new_lines.contains(l))
                    .take(40)
                    .collect::<Vec<_>>(),
            );
        }
    }
}
