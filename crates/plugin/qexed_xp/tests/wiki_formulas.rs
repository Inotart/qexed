//! MC Wiki 表格逐项核对：Now 0..=64、1.3.1 0..=40、Beta 1.8 0..=50。
//!
//! 数据来源：
//! - <https://minecraft.wiki/w/Experience>（`Leveling up` 表 + 三段逆公式 + Useful numbers）
//! - <https://minecraft.wiki/w/Experience/Before_14w02a>
//! - <https://minecraft.wiki/w/Experience/Before_12w23a>
//! - 26.4.1 `net.minecraft.world.entity.player.Player.getXpNeededForNextLevel`

use qexed_xp::{
    BuiltinFormula, JE_MAX_LEVEL_BEFORE_NEEDED_OVERFLOW, JE_WIKI_BAR_DISAPPEAR_LEVEL,
    VANILLA_MAX_TOTAL_EXPERIENCE, XpHook,
};

/// `(累计经验, 与上一级差值)`，索引 `level - 1`。
const NOW_WIKI: [(i32, i32); 64] = [
    (7, 7), (16, 9), (27, 11), (40, 13), (55, 15), (72, 17), (91, 19), (112, 21),
    (135, 23), (160, 25), (187, 27), (216, 29), (247, 31), (280, 33), (315, 35), (352, 37),
    (394, 42), (441, 47), (493, 52), (550, 57), (612, 62), (679, 67), (751, 72), (828, 77),
    (910, 82), (997, 87), (1089, 92), (1186, 97), (1288, 102), (1395, 107), (1507, 112),
    (1628, 121), (1758, 130), (1897, 139), (2045, 148), (2202, 157), (2368, 166), (2543, 175),
    (2727, 184), (2920, 193), (3122, 202), (3333, 211), (3553, 220), (3782, 229), (4020, 238),
    (4267, 247), (4523, 256), (4788, 265), (5062, 274), (5345, 283), (5637, 292), (5938, 301),
    (6248, 310), (6567, 319), (6895, 328), (7232, 337), (7578, 346), (7933, 355), (8297, 364),
    (8670, 373), (9052, 382), (9443, 391), (9843, 400), (10252, 409),
];

const V131_WIKI: [(i32, i32); 40] = [
    (17, 17), (34, 17), (51, 17), (68, 17), (85, 17), (102, 17), (119, 17), (136, 17),
    (153, 17), (170, 17), (187, 17), (204, 17), (221, 17), (238, 17), (255, 17), (272, 17),
    (292, 20), (315, 23), (341, 26), (370, 29), (402, 32), (437, 35), (475, 38), (516, 41),
    (560, 44), (607, 47), (657, 50), (710, 53), (766, 56), (825, 59), (887, 62), (956, 69),
    (1032, 76), (1115, 83), (1205, 90), (1302, 97), (1406, 104), (1517, 111), (1635, 118),
    (1760, 125),
];

const BETA18_WIKI: [(i32, i32); 50] = [
    (7, 7), (17, 10), (31, 14), (48, 17), (69, 21), (93, 24), (121, 28), (152, 31),
    (187, 35), (225, 38), (267, 42), (312, 45), (361, 49), (413, 52), (469, 56), (528, 59),
    (591, 63), (657, 66), (727, 70), (800, 73), (877, 77), (957, 80), (1041, 84), (1128, 87),
    (1219, 91), (1313, 94), (1411, 98), (1512, 101), (1617, 105), (1725, 108), (1837, 112),
    (1952, 115), (2071, 119), (2193, 122), (2319, 126), (2448, 129), (2581, 133), (2717, 136),
    (2857, 140), (3000, 143), (3147, 147), (3297, 150), (3451, 154), (3608, 157), (3769, 161),
    (3933, 164), (4101, 168), (4272, 171), (4447, 175), (4625, 178),
];

fn assert_wiki_table(formula: BuiltinFormula, table: &[(i32, i32)]) {
    let hook: &dyn XpHook = &formula;
    assert_eq!(hook.state_for_total(0), (0.0, 0, 0));
    assert_eq!(hook.total_xp_for_level(0), 0);
    let mut prev_total = 0;
    for (idx, &(total, diff)) in table.iter().enumerate() {
        let level = (idx + 1) as i32;
        assert_eq!(
            hook.needed_for_next_level(level - 1),
            diff,
            "{formula:?} needed_for_next_level({})",
            level - 1
        );
        assert_eq!(
            hook.total_xp_for_level(level),
            total,
            "{formula:?} total_xp_for_level({level})"
        );
        assert_eq!(total - prev_total, diff, "{formula:?} table diff consistency at {level}");
        assert_eq!(
            hook.state_for_total(total),
            (0.0, level, total),
            "{formula:?} state_for_total({total})"
        );
        // 区间内任一总量都应落回同一等级与线性进度。
        let mid = prev_total + diff / 2;
        if mid > prev_total {
            let (progress, mid_level, mid_total) = hook.state_for_total(mid);
            assert_eq!(mid_level, level - 1, "{formula:?} mid level for {mid}");
            assert_eq!(mid_total, mid);
            let expected = (mid - prev_total) as f32 / diff as f32;
            assert!(
                (progress - expected).abs() < 1e-6,
                "{formula:?} mid progress for {mid}: {progress} vs {expected}"
            );
        }
        prev_total = total;
    }
}

#[test]
fn now_matches_wiki_0_to_64() {
    let hook: &dyn XpHook = &BuiltinFormula::Now;
    assert_wiki_table(BuiltinFormula::Now, &NOW_WIKI);
    assert_eq!(hook.needed_for_next_level(0), 7);
    assert_eq!(hook.needed_for_next_level(15), 37);
    assert_eq!(hook.needed_for_next_level(16), 42);
    assert_eq!(hook.needed_for_next_level(30), 112);
    assert_eq!(hook.needed_for_next_level(31), 121);
    assert_eq!(hook.total_xp_for_level(1), 7);
    assert_eq!(hook.total_xp_for_level(15), 315);
    assert_eq!(hook.total_xp_for_level(16), 352);
    assert_eq!(hook.total_xp_for_level(30), 1395);
    assert_eq!(hook.total_xp_for_level(31), 1507);
    assert_eq!(hook.total_xp_for_level(64), 10252);

    // MC Wiki 三段逆公式逐总量核对（0..=10252）。
    for total in 0..=NOW_WIKI[63].0 {
        let expected_level = if total <= 352 {
            ((f64::from(total) + 9.0).sqrt() - 3.0).floor() as i32
        } else if total <= 1507 {
            (8.1 + (0.4 * (f64::from(total) - 7839.0 / 40.0)).sqrt()).floor() as i32
        } else {
            (325.0 / 18.0
                + ((2.0 / 9.0) * (f64::from(total) - 54215.0 / 72.0)).sqrt())
            .floor() as i32
        };
        assert_eq!(
            BuiltinFormula::Now.level_for_total(total),
            expected_level,
            "Now inverse mismatch at total={total}"
        );
        assert_eq!(hook.state_for_total(total).1, expected_level);
    }
}

#[test]
fn v131_matches_wiki_0_to_40() {
    let hook: &dyn XpHook = &BuiltinFormula::V131;
    assert_wiki_table(BuiltinFormula::V131, &V131_WIKI);
    assert_eq!(hook.needed_for_next_level(0), 17);
    assert_eq!(hook.needed_for_next_level(14), 17);
    assert_eq!(hook.needed_for_next_level(15), 17);
    assert_eq!(hook.needed_for_next_level(16), 20);
    assert_eq!(hook.needed_for_next_level(29), 59);
    assert_eq!(hook.needed_for_next_level(30), 62);
    assert_eq!(hook.total_xp_for_level(15), 255);
    assert_eq!(hook.total_xp_for_level(16), 272);
    assert_eq!(hook.total_xp_for_level(30), 825);
    assert_eq!(hook.total_xp_for_level(31), 887);
    assert_eq!(hook.total_xp_for_level(40), 1760);
}

#[test]
fn beta18_matches_wiki_0_to_50_and_equivalent_formulas() {
    let hook: &dyn XpHook = &BuiltinFormula::Beta18;
    assert_wiki_table(BuiltinFormula::Beta18, &BETA18_WIKI);
    assert_eq!(hook.total_xp_for_level(1), 7);
    assert_eq!(hook.total_xp_for_level(10), 225);
    assert_eq!(hook.total_xp_for_level(20), 800);
    assert_eq!(hook.total_xp_for_level(30), 1725);
    assert_eq!(hook.total_xp_for_level(40), 3000);
    assert_eq!(hook.total_xp_for_level(50), 4625);

    for level in 0..50 {
        let l = i64::from(level);
        // 精确等价式：needed = floor(3.5 L + 7) = floor(7 (L + 2) / 2)
        assert_eq!(i64::from(hook.needed_for_next_level(level)), 7 * (l + 2) / 2);
        assert_eq!(
            i64::from(hook.needed_for_next_level(level)),
            (3.5 * f64::from(level) + 7.0).floor() as i64
        );
    }
    // 前 5 步 +3/+4 交替，作为 Wiki 表 diff 特征的显式断言。
    let first_diffs: Vec<i32> = (0..8).map(|level| hook.needed_for_next_level(level)).collect();
    assert_eq!(first_diffs, vec![7, 10, 14, 17, 21, 24, 28, 31]);

    // Beta 1.8 代数逆公式 floor((sqrt(100 + 28T) - 10) / 7) 逐总量核对。
    for total in 0..=BETA18_WIKI[49].0 {
        assert_eq!(
            BuiltinFormula::Beta18.level_for_total(total),
            BuiltinFormula::beta18_inverse_closed_form(total),
            "Beta 1.8 inverse mismatch at total={total}"
        );
    }
}

#[test]
fn boundary_and_i32_max_invariants_hold_for_all_formulas() {
    for formula in [
        BuiltinFormula::Now,
        BuiltinFormula::V131,
        BuiltinFormula::Beta18,
    ] {
        let hook: &dyn XpHook = &formula;
        assert_eq!(hook.needed_for_next_level(-1), hook.needed_for_next_level(0));
        assert_eq!(hook.total_xp_for_level(-5), 0);
        assert_eq!(hook.state_for_total(-10), (0.0, 0, 0));
        assert_eq!(hook.needed_for_next_level(i32::MAX), i32::MAX);
        assert_eq!(hook.total_xp_for_level(i32::MAX), i32::MAX);

        let (progress, level, total) = hook.state_for_total(i32::MAX);
        assert_eq!(total, i32::MAX);
        assert!(formula.total_xp_for_level_i128(level) <= i128::from(i32::MAX));
        assert!((0.0..=1.0).contains(&progress));
        // 稳定不动点：用 state_for_total 的返回值再查一次不变。
        assert_eq!(hook.state_for_total(total), (progress, level, total));
        let (p2, l2, t2) = hook.add_experience(total, level, progress, 1);
        assert_eq!((p2, l2, t2), (progress, level, i32::MAX));
        let (p3, l3, t3) = hook.add_experience(total, level, progress, i32::MIN);
        assert_eq!((p3, l3, t3), (0.0, 0, 0));
    }

    // Wiki Useful numbers：JE 经验条消失阈值等级 238609312（所需 9L-158 超出 i32::MAX），0→30 需 1395。
    assert_eq!(JE_WIKI_BAR_DISAPPEAR_LEVEL, 238_609_312);
    assert_eq!(JE_MAX_LEVEL_BEFORE_NEEDED_OVERFLOW, 238_609_311);
    assert_eq!(VANILLA_MAX_TOTAL_EXPERIENCE, i32::MAX);
    assert_eq!(BuiltinFormula::Now.total_xp_for_level(30), 1395);
    assert!(
        BuiltinFormula::Now.needed_for_next_level_i128(JE_MAX_LEVEL_BEFORE_NEEDED_OVERFLOW)
            <= i128::from(i32::MAX)
    );
    assert!(
        BuiltinFormula::Now.needed_for_next_level_i128(JE_WIKI_BAR_DISAPPEAR_LEVEL)
            > i128::from(i32::MAX)
    );
    assert_eq!(
        BuiltinFormula::Now.needed_for_next_level(JE_WIKI_BAR_DISAPPEAR_LEVEL),
        i32::MAX
    );
}

#[test]
fn add_experience_and_give_levels_follow_vanilla_semantics() {
    let now: &dyn XpHook = &BuiltinFormula::Now;
    // 正向累加：0 + 7 = L1；+ 9 = L2；+ 5 进入 L2 的 5/11。
    let (p, l, t) = now.add_experience(0, 0, 0.0, 7);
    assert_eq!((p, l, t), (0.0, 1, 7));
    let (p, l, t) = now.add_experience(t, l, p, 9);
    assert_eq!((p, l, t), (0.0, 2, 16));
    let (p, l, t) = now.add_experience(t, l, p, 5);
    assert_eq!(l, 2);
    assert_eq!(t, 21);
    assert!((p - 5.0 / 11.0).abs() < 1e-6);
    assert_eq!(now.state_for_total(21), (p, l, t));

    // 负数逐级扣回：从 L30 1395 XP 扣 1395 → L0、0 XP。
    let (p, l, t) = now.add_experience(1395, 30, 0.0, -1395);
    assert_eq!((p, l, t), (0.0, 0, 0));
    // 从 L2 + 5/11 扣 10 XP → L1 + 4/9（累计 11）。
    let (p, l, t) = now.add_experience(21, 2, 5.0 / 11.0, -10);
    assert_eq!((l, t), (1, 11));
    assert!((p - 4.0 / 9.0).abs() < 1e-6);
    assert_eq!(now.state_for_total(11), (p, l, t));

    // giveExperienceLevels 饱和加且进度归零。
    let (p, l, t) = now.give_experience_levels(21, 2, 5.0 / 11.0, 28);
    assert_eq!((p, l, t), (0.0, 30, 1395));
    let (p, l, t) = now.give_experience_levels(1395, 30, 0.0, -100);
    assert_eq!((p, l, t), (0.0, 0, 0));
    let (p, l, t) = now.give_experience_levels(0, 10, 0.0, i32::MAX);
    // 等级饱和加超过 i32::MAX 累计可表示范围时，收敛到 max_total 对应的真实状态。
    assert_eq!((p, l, t), now.state_for_total(i32::MAX));

    // 旧版公式同样满足 add_experience 与 state_for_total 一致性。
    for formula in [BuiltinFormula::V131, BuiltinFormula::Beta18] {
        let hook: &dyn XpHook = &formula;
        let target = hook.total_xp_for_level(20);
        let (p, l, t) = hook.add_experience(0, 0, 0.0, target);
        assert_eq!((p, l, t), (0.0, 20, target), "{formula:?}");
        let (p, l, t) = hook.add_experience(t, l, p, -target);
        assert_eq!((p, l, t), (0.0, 0, 0), "{formula:?}");
        let (p, l, t) = hook.give_experience_levels(0, 0, 0.0, 20);
        assert_eq!((p, l, t), (0.0, 20, target), "{formula:?}");
    }
}
