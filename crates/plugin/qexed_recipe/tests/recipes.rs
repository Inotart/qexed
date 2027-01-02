//! `qexed_recipe` 集成测试：静态层等价性、真实类型解析、匹配向量、分层覆盖与插件生命周期。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, RwLock};

use qexed_kernel::{KernelError, Plugin, PluginContext, PluginHost, PluginManifest};
use qexed_recipe::config::{CONFIG_NAME, RecipeConfig, apply_config_event};
use qexed_recipe::model::{
    Ingredient, Recipe, RecipeCategory, RecipeData, RecipeError, RecipeKind, ResourceLocation,
};
use qexed_recipe::parse::parse_recipe_json;
use qexed_recipe::registry::{RecipeLayer, RecipeProvider, RecipeRegistry};
use qexed_recipe::validator::{ItemValidator, TagIndex};
use qexed_recipe::TagMatcher;
use qexed_recipe::{
    QexedRecipePlugin, VANILLA_RECIPE_COUNT, VANILLA_SHA256, VANILLA_TAG_COUNT,
    register_json_for_context, register_recipe_with_priority, vanilla_manifest, vanilla_table,
};
use serde_json::Value;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn assets_dir() -> PathBuf {
    crate_dir().join("assets/vanilla")
}

fn collect_recipe_paths(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read recipe dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect_recipe_paths(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "json") {
            out.push(path);
        }
    }
}

fn rl(id: &str) -> ResourceLocation {
    ResourceLocation::parse(id).expect("valid resource location")
}

fn make_custom_shaped(id: &str, output: &str, pattern: &[&str]) -> Recipe {
    let mut pattern_rows = Vec::new();
    for row in pattern {
        pattern_rows.push((*row).to_string());
    }
    let mut key = std::collections::BTreeMap::new();
    key.insert('#', Ingredient::Item("minecraft:oak_planks".to_string()));
    Recipe {
        id: rl(id),
        kind: RecipeKind::CraftingShaped,
        category: Some(RecipeCategory::Building),
        group: Some("custom".to_string()),
        result: Some(qexed_recipe::ResultItem {
            item: output.to_string(),
            count: 1,
        }),
        data: RecipeData::Shaped {
            pattern: pattern_rows,
            key,
        },
    }
}

fn run_gen_recipes(args: &[&str]) -> Option<std::process::Output> {
    let script = crate_dir().join("tools/gen_recipes.py");
    for python in ["python3", "python"] {
        match Command::new(python).arg(&script).args(args).output() {
            Ok(output) => return Some(output),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => panic!("failed to invoke {python}: {err}"),
        }
    }
    None
}

fn json_file_count(dir: &Path) -> usize {
    let mut count = 0;
    for entry in std::fs::read_dir(dir).expect("read JSON dir") {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            count += json_file_count(&path);
        } else if path.extension().is_some_and(|ext| ext == "json") {
            count += 1;
        }
    }
    count
}

/// 无官方 jar 的 CI 路径：仅校验入库资产/manifest/静态表一致性（纯 Rust，不依赖 Python）。
fn verify_committed_assets_without_jar(assets: &Path) {
    let manifest: Value = serde_json::from_str(
        &std::fs::read_to_string(assets.join("manifest.json")).expect("committed manifest.json"),
    )
    .expect("valid manifest.json");
    assert_eq!(manifest["schema_version"], 1);
    assert_eq!(manifest["recipe_count"], 2107);
    assert_eq!(manifest["tag_count"], 241);
    assert_eq!(manifest["sha256"], VANILLA_SHA256);
    assert_eq!(manifest["type_counts"].as_object().map_or(0, |obj| obj.len()), 22);
    assert_eq!(vanilla_manifest().sha256, VANILLA_SHA256);
    assert_eq!(vanilla_table().len(), 2107);

    for (dir, expected) in [
        (assets.join("minecraft/recipe"), 2107),
        (assets.join("minecraft/tags/item"), 241),
    ] {
        assert_eq!(json_file_count(&dir), expected, "asset count drift in {}", dir.display());
        let mut paths = Vec::new();
        collect_recipe_paths(&dir, &mut paths);
        for path in paths {
            let raw = std::fs::read(&path).expect("read committed JSON");
            assert!(
                !raw.windows(2).any(|w| w == b"\r\n"),
                "CRLF in {}",
                path.display()
            );
            serde_json::from_slice::<Value>(&raw)
                .unwrap_or_else(|err| panic!("invalid JSON {}: {err}", path.display()));
        }
    }
}

#[test]
fn gen_recipes_check_matches_official_jar() {
    let root = crate_dir();
    let assets = assets_dir();
    let jar = std::env::var_os("QEXED_RECIPE_JAR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            root.join(
                "../../protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar",
            )
        });

    if jar.is_file() {
        // 本地存在官方 jar：保持逐字段等价门禁，不弱化。
        let jar_arg = jar.to_string_lossy().to_string();
        let out_arg = assets.to_string_lossy().to_string();
        let output = run_gen_recipes(&["--check", "--jar", &jar_arg, "--out", &out_arg])
            .expect("python3 or python is required for --check with official jar");
        let report = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "gen_recipes.py --check failed: {report}"
        );
        assert!(report.contains("--check OK"), "unexpected report: {report}");
        assert!(report.contains("2107 recipes"));
        assert!(report.contains("241 tags"));
    } else {
        // CI / 无官方 jar：退化为入库资产一致性校验（含 manifest sha256、LF 与 JSON 解析）。
        verify_committed_assets_without_jar(&assets);
        let out_arg = assets.to_string_lossy().to_string();
        if let Some(output) = run_gen_recipes(&["--check-assets", "--out", &out_arg]) {
            let report = String::from_utf8_lossy(&output.stderr);
            assert!(
                output.status.success(),
                "gen_recipes.py --check-assets failed: {report}"
            );
            assert!(report.contains("--check-assets OK"), "unexpected report: {report}");
        }
    }
}

#[test]
fn static_table_is_field_by_field_equivalent_to_exported_json() {
    let table = vanilla_table();
    let manifest = vanilla_manifest();
    assert_eq!(table.len(), 2107);
    assert_eq!(VANILLA_RECIPE_COUNT, 2107);
    assert_eq!(VANILLA_TAG_COUNT, 241);
    assert_eq!(VANILLA_SHA256, manifest.sha256);
    assert_eq!(manifest.sha256, "5472f4b8477fbb478c07058c2a62d1904260245ae81349c3e452fa44c12f717b");

    let manifest_json: Value = serde_json::from_str(
        &std::fs::read_to_string(assets_dir().join("manifest.json")).expect("manifest"),
    )
    .expect("valid manifest JSON");
    assert_eq!(manifest_json["sha256"], manifest.sha256);
    assert_eq!(manifest_json["recipe_count"], table.len());
    assert_eq!(manifest_json["tag_count"], 241);

    let mut paths = Vec::new();
    collect_recipe_paths(&assets_dir().join("minecraft/recipe"), &mut paths);
    assert_eq!(paths.len(), 2107);

    let mut seen = BTreeSet::new();
    for path in &paths {
        let id = path.file_stem().expect("recipe stem").to_string_lossy().to_string();
        let id = rl(&format!("minecraft:{id}"));
        let value: Value =
            serde_json::from_str(&std::fs::read_to_string(path).expect("recipe file"))
                .expect("valid recipe JSON");
        let expected = parse_recipe_json(&id.as_str(), &value).expect("parse exported JSON");
        let actual = table.get(&id).unwrap_or_else(|| panic!("missing static recipe {id}"));
        assert_eq!(actual, &expected, "static table drift on {id}");
        assert!(seen.insert(id));
    }
    assert_eq!(seen.len(), table.len());

    // 稠密索引：按类型计数、按产物下标均与原版 JSON 对齐。
    let counts = table.type_counts();
    for (idx, kind) in RecipeKind::ALL.iter().enumerate() {
        let expected = manifest_json["type_counts"][kind.as_str()].as_u64().unwrap() as u16;
        assert_eq!(counts[idx], expected, "type count drift on {}", kind);
        assert_eq!(table.by_kind(*kind).len(), usize::from(expected));
    }
    let by_output_index = table.by_output_index();
    assert_eq!(by_output_index.len(), 2086); // 21 条原版配方（smithing_trim 等）无产物
    let mut indexed_items: Vec<&str> = by_output_index
        .iter()
        .map(|&idx| table.all()[idx as usize].output_item().expect("indexed recipe has output"))
        .collect();
    let mut expected_items: Vec<&str> = table
        .all()
        .iter()
        .filter_map(|recipe| recipe.output_item())
        .collect();
    expected_items.sort_unstable();
    indexed_items.sort_unstable();
    expected_items.sort_unstable();
    assert_eq!(indexed_items, expected_items);
    indexed_items.dedup();
    for item in indexed_items {
        assert_eq!(
            table.by_output(item).len(),
            expected_items.iter().filter(|&&x| x == item).count()
        );
    }
}

#[test]
fn all_22_real_vanilla_types_parse_without_invention() {
    let table = vanilla_table();
    let manifest = vanilla_manifest();
    assert_eq!(RecipeKind::ALL.len(), 22);
    assert_eq!(manifest.type_count, 22);
    assert_eq!(table.type_counts().iter().map(|&c| usize::from(c)).sum::<usize>(), table.len());
    for kind in RecipeKind::ALL {
        assert!(
            table.by_kind(kind).iter().any(|recipe| recipe.kind == kind),
            "no vanilla recipes parsed for real type {}",
            kind
        );
    }
    assert_eq!(table.by_kind(RecipeKind::Brewing).len(), 292);
    assert_eq!(table.by_kind(RecipeKind::StoneCutting).len(), 382);
    assert_eq!(table.by_kind(RecipeKind::SmithingTrim).len(), 18);
    assert_eq!(table.by_kind(RecipeKind::CraftingSpecialRepairitem).len(), 1);
}

#[test]
fn shaped_translation_trim_and_exact_grid_semantics() {
    let registry = RecipeRegistry::new();
    let tags = TagIndex::new();
    let stick = registry.recipe(&rl("minecraft:stick")).expect("stick recipe");
    assert_eq!(stick.kind, RecipeKind::CraftingShaped);
    assert_eq!(
        stick.result.as_ref().map(|r| (r.item.as_str(), r.count)),
        Some(("minecraft:stick", 4))
    );
    let empty = "";
    let plank = "minecraft:oak_planks";
    let mut grid_2x2 = vec![empty; 4];
    grid_2x2[0] = plank;
    grid_2x2[2] = plank;
    assert!(qexed_recipe::matcher::match_grid_recipe(&stick, &grid_2x2, 2, 2, &tags));

    // 在 3×3 中平移（右下角 2×1），其余格为空。
    let mut grid_3x3 = vec![empty; 9];
    grid_3x3[4] = plank;
    grid_3x3[7] = plank;
    assert!(qexed_recipe::matcher::match_grid_recipe(&stick, &grid_3x3, 3, 3, &tags));
    // 额外填入物品后必须失配。
    grid_3x3[0] = plank;
    assert!(!qexed_recipe::matcher::match_grid_recipe(&stick, &grid_3x3, 3, 3, &tags));

    // 自定义带空白边的 pattern 必须裁剪后平移匹配（可与 1×1 网格匹配）。
    let padded = make_custom_shaped("demo:padded", "minecraft:oak_door", &["   ", " # ", "   "]);
    let one_cell = vec![plank];
    assert!(qexed_recipe::matcher::match_grid_recipe(&padded, &one_cell, 1, 1, &tags));
    let RecipeData::Shaped { pattern, key } = &padded.data else {
        panic!("shaped expected");
    };
    assert!(qexed_recipe::matcher::match_shaped(pattern, key, &one_cell, 1, 1, &tags));
}

#[test]
fn shapeless_multiset_and_tag_matching() {
    let registry = RecipeRegistry::new();
    let tags = TagIndex::new();
    let planks = registry.recipe(&rl("minecraft:oak_planks")).expect("oak_planks");
    assert_eq!(planks.kind, RecipeKind::CraftingShapeless);
    assert_eq!(planks.result.as_ref().map(|r| r.count), Some(4));

    // 26.4.1 真实火把配方是 shaped：X(煤/木炭) 在上、#(木棍) 在下。
    let torch = registry.recipe(&rl("minecraft:torch")).expect("torch");
    assert_eq!(torch.kind, RecipeKind::CraftingShaped);
    assert_eq!(torch.result.as_ref().map(|r| r.count), Some(4));
    assert!(qexed_recipe::matcher::match_grid_recipe(
        &torch,
        &["minecraft:coal", "minecraft:stick"],
        1,
        2,
        &tags
    ));
    assert!(qexed_recipe::matcher::match_grid_recipe(
        &torch,
        &["minecraft:charcoal", "minecraft:stick"],
        1,
        2,
        &tags
    ));
    assert!(!qexed_recipe::matcher::match_grid_recipe(
        &torch,
        &["minecraft:stick", "minecraft:coal"],
        1,
        2,
        &tags
    ));

    // 真实 shapeless 多重集：打火石（铁锭 + 燧石），顺序无关且数量严格。
    let flint_and_steel = registry
        .recipe(&rl("minecraft:flint_and_steel"))
        .expect("flint_and_steel");
    assert_eq!(flint_and_steel.kind, RecipeKind::CraftingShapeless);
    let grid = ["minecraft:iron_ingot", "minecraft:flint"];
    let reversed = ["minecraft:flint", "minecraft:iron_ingot"];
    assert!(qexed_recipe::matcher::match_grid_recipe(&flint_and_steel, &grid, 2, 1, &tags));
    assert!(qexed_recipe::matcher::match_grid_recipe(&flint_and_steel, &reversed, 2, 1, &tags));
    assert!(!qexed_recipe::matcher::match_grid_recipe(
        &flint_and_steel,
        &["minecraft:iron_ingot", "minecraft:iron_ingot"],
        2,
        1,
        &tags
    ));

    // #minecraft:planks 静态标签展开（13 种木板）支持原版木棍配方。
    assert!(tags.contains("#minecraft:planks", "minecraft:oak_planks"));
    assert!(tags.contains("#minecraft:planks", "minecraft:cherry_planks"));
    assert!(!tags.contains("#minecraft:planks", "minecraft:stone"));
    assert_eq!(tags.static_tag_count(), 241);
    let stick = registry.recipe(&rl("minecraft:stick")).expect("stick");
    assert!(qexed_recipe::matcher::match_grid_recipe(
        &stick,
        &["minecraft:cherry_planks", "", "minecraft:cherry_planks", ""],
        2,
        2,
        &tags
    ));
    assert_eq!(
        registry.match_crafting_grid(&["minecraft:oak_log", "", "", ""], 2, 2),
        Some(planks)
    );
}

#[test]
fn cooking_recipes_keep_vanilla_26_4_1_duration_and_experience() {
    let registry = RecipeRegistry::new();
    let cases = [
        ("minecraft:baked_potato", "minecraft:potato", 200, 0.35),
        ("minecraft:baked_potato_from_smoking", "minecraft:potato", 200, 0.35),
        ("minecraft:baked_potato_from_campfire_cooking", "minecraft:potato", 600, 0.35),
        ("minecraft:coal_from_blasting_coal_ore", "minecraft:coal_ore", 200, 0.1),
    ];
    for (id, input, ticks, xp) in cases {
        let recipe = registry.recipe(&rl(id)).unwrap_or_else(|| panic!("cooking recipe {id}"));
        match &recipe.data {
            RecipeData::Cooking {
                ingredient,
                cooking_time,
                experience,
                ..
            } => {
                assert_eq!(ingredient, &Ingredient::Item(input.to_string()));
                assert_eq!(*cooking_time, ticks, "cookingtime drift on {id}");
                assert!((experience - xp).abs() < f32::EPSILON, "experience drift on {id}");
            }
            other => panic!("{id} is not cooking: {other:?}"),
        }
    }
    assert_eq!(
        registry
            .cooking_recipe_for("minecraft:potato", qexed_recipe::CookingKind::CampfireCooking)
            .map(|r| r.id.as_str()),
        Some("minecraft:baked_potato_from_campfire_cooking".to_string())
    );
    assert_eq!(
        registry
            .cooking_recipe_for("minecraft:potato", qexed_recipe::CookingKind::Smelting)
            .map(|r| r.id.as_str()),
        Some("minecraft:baked_potato".to_string())
    );
    assert_eq!(registry.smelting_recipes().len(), 73);
    assert_eq!(registry.by_category(RecipeCategory::Food).len(), 27);
    assert!(
        registry
            .by_output("minecraft:charcoal")
            .iter()
            .all(|r| r.kind == RecipeKind::Smelting)
    );
}

#[test]
fn registry_loader_validates_item_ids_against_779_registry() {
    let validator = ItemValidator::new();
    assert_eq!(validator.len(), 1686);
    assert_eq!(validator.item_id("minecraft:stick"), Some(1083));
    assert_eq!(validator.item_id("stick"), Some(1083));
    assert!(validator.contains("minecraft:oak_planks"));
    assert!(!validator.contains("minecraft:not_a_real_item"));
    assert_eq!(
        validator.validate("minecraft:not_a_real_item"),
        Err(RecipeError::UnknownItem("minecraft:not_a_real_item".to_string()))
    );

    let registry = RecipeRegistry::new();
    let bad_output = make_custom_shaped("demo:bad_output", "minecraft:missing_item", &["#"]);
    assert_eq!(
        registry.register("demo.plugin", bad_output),
        Err(RecipeError::UnknownItem("minecraft:missing_item".to_string()))
    );
    let mut bad_ingredient = make_custom_shaped("demo:bad_ingredient", "minecraft:stick", &["#"]);
    if let RecipeData::Shaped { key, .. } = &mut bad_ingredient.data {
        key.insert('#', Ingredient::Item("minecraft:missing_ingredient".to_string()));
    }
    assert_eq!(
        registry.register("demo.plugin", bad_ingredient),
        Err(RecipeError::UnknownItem("minecraft:missing_ingredient".to_string()))
    );
    assert_eq!(registry.plugin_claim_count(), 0);

    // 关闭严格校验后允许自定义物品 ID。
    let relaxed = Arc::new(RwLock::new(RecipeConfig {
        strict_item_validation: false,
        ..RecipeConfig::default()
    }));
    let loose = RecipeRegistry::with_config(relaxed);
    loose
        .register("demo.plugin", make_custom_shaped("demo:loose", "minecraft:custom_item", &["#"]))
        .expect("relaxed validation");
    assert_eq!(loose.get("demo:loose").map(|r| r.id.as_str()), Some("demo:loose".to_string()));
}

#[test]
fn json_layer_adds_overrides_and_rolls_back_without_touching_static_table() {
    let registry = RecipeRegistry::new();
    let vanilla_before = registry.vanilla().get(&rl("minecraft:stick")).cloned();
    assert_eq!(registry.effective_with_layer(&rl("minecraft:stick")).map(|(_, l)| l), Some(RecipeLayer::VanillaStatic));

    let json = r##"{
        "minecraft:stick": {
            "type": "minecraft:crafting_shaped",
            "pattern": ["#", "#"],
            "key": {"#": "minecraft:oak_planks"},
            "result": {"id": "minecraft:stick", "count": 64}
        },
        "demo:super_sword": {
            "type": "minecraft:crafting_shapeless",
            "ingredients": ["minecraft:diamond", "minecraft:stick"],
            "result": {"id": "minecraft:diamond_sword", "count": 1}
        }
    }"##;
    assert_eq!(registry.register_json(json), Ok(2));
    assert_eq!(registry.json_count(), 2);
    let (overridden, layer) = registry
        .effective_with_layer(&rl("minecraft:stick"))
        .expect("stick");
    assert_eq!(layer, RecipeLayer::Json);
    assert_eq!(overridden.result.map(|r| r.count), Some(64));
    assert_eq!(
        registry.effective_with_layer(&rl("demo:super_sword")).map(|(_, l)| l),
        Some(RecipeLayer::Json)
    );
    assert_eq!(registry.vanilla().get(&rl("minecraft:stick")), vanilla_before.as_ref());
    assert_eq!(registry.vanilla().len(), 2107);

    assert!(registry.remove_json(&rl("minecraft:stick")));
    assert_eq!(registry.effective_with_layer(&rl("minecraft:stick")).map(|(_, l)| l), Some(RecipeLayer::VanillaStatic));
    assert!(registry.restore_vanilla(&rl("demo:super_sword")));
    assert_eq!(registry.json_count(), 0);
    assert_eq!(registry.count(), 2107);
}

#[test]
fn plugin_priority_rollback_and_conflict_diagnostics() {
    let registry = RecipeRegistry::new();
    let json = r##"{
        "id": "minecraft:stick",
        "type": "minecraft:crafting_shaped",
        "pattern": ["#", "#"],
        "key": {"#": "minecraft:oak_planks"},
        "result": {"id": "minecraft:stick", "count": 8}
    }"##;
    assert_eq!(registry.register_json_for_plugin(Some("pack.json"), json), Ok(1));

    let recipe_a = make_custom_shaped("minecraft:stick", "minecraft:stick", &["#", "#"]);
    let mut recipe_b = recipe_a.clone();
    recipe_b.result.as_mut().expect("result").count = 32;
    let mut recipe_c = recipe_a.clone();
    recipe_c.result.as_mut().expect("result").count = 16;

    assert_eq!(registry.register("plugin.low", recipe_a.clone()), Ok(()));
    assert_eq!(registry.register("plugin.high", recipe_b.clone()), Ok(()));
    assert_eq!(registry.register_with_priority("plugin.prio", 10, recipe_c), Ok(()));
    // 同优先级后注册获胜；更高优先级覆盖之。
    assert_eq!(registry.effective(&rl("minecraft:stick")).unwrap().result.unwrap().count, 16);

    let conflict = registry.diagnose(&rl("minecraft:stick")).expect("conflict");
    assert!(conflict.vanilla_exists && conflict.json_exists);
    assert_eq!(conflict.plugin_claims.len(), 3);
    assert_eq!(conflict.active_layer, RecipeLayer::Plugin);
    assert_eq!(registry.conflicts().len(), 1);

    assert!(registry.unregister_plugin("plugin.prio"));
    assert_eq!(registry.effective(&rl("minecraft:stick")).unwrap().result.unwrap().count, 32);
    assert!(registry.unregister_plugin("plugin.high"));
    assert_eq!(registry.effective(&rl("minecraft:stick")).unwrap().result.unwrap().count, 1);
    assert!(registry.unregister_plugin("plugin.low"));
    assert_eq!(registry.effective_with_layer(&rl("minecraft:stick")).map(|(_, l)| l), Some(RecipeLayer::Json));
    assert_eq!(registry.effective(&rl("minecraft:stick")).unwrap().result.unwrap().count, 8);
    assert_eq!(registry.remove_plugin("pack.json"), 1);
    assert_eq!(registry.effective_with_layer(&rl("minecraft:stick")).map(|(_, l)| l), Some(RecipeLayer::VanillaStatic));
    assert_eq!(registry.effective(&rl("minecraft:stick")).unwrap().result.unwrap().count, 4);
    assert!(registry.conflicts().is_empty());
}

#[test]
fn register_remove_by_resource_location_and_query_api() {
    let registry = RecipeRegistry::new();
    let before = registry.count();
    let custom = make_custom_shaped("demo:custom_table", "minecraft:crafting_table", &["###"]);
    registry.register("demo.plugin", custom).expect("register");
    assert_eq!(registry.count(), before + 1);
    assert_eq!(
        RecipeProvider::recipe(&registry, &rl("demo:custom_table")).map(|r| r.id.as_str()),
        Some("demo:custom_table".to_string())
    );
    assert!(
        registry
            .by_output("minecraft:crafting_table")
            .iter()
            .any(|r| r.id == rl("demo:custom_table"))
    );
    assert!(
        registry
            .by_category(RecipeCategory::Building)
            .iter()
            .any(|r| r.id == rl("demo:custom_table"))
    );
    assert_eq!(registry.vanilla().len(), 2107);
    assert!(registry.remove(&rl("demo:custom_table")));
    assert_eq!(registry.count(), before);
    assert_eq!(registry.recipe(&rl("demo:custom_table")), None);
}

#[test]
fn tag_resolution_and_plugin_tag_rollback() {
    let tags = TagIndex::new();
    assert!(tags.contains("#minecraft:planks", "minecraft:oak_planks"));
    assert!(tags.contains("#minecraft:enchantable/weapon", "minecraft:mace"));
    assert!(tags.contains("#minecraft:enchantable/weapon", "minecraft:diamond_sword"));
    assert!(!tags.contains("#minecraft:planks", "minecraft:diamond"));

    tags.register_tag(
        "demo.plugin",
        "#minecraft:planks",
        ["minecraft:diamond"],
        10,
    );
    assert!(tags.contains("#minecraft:planks", "minecraft:diamond"));
    assert!(!tags.contains("#minecraft:planks", "minecraft:oak_planks"));
    assert!(tags.remove_tag("demo.plugin", None));
    assert!(tags.contains("#minecraft:planks", "minecraft:oak_planks"));
    assert!(!tags.contains("#minecraft:planks", "minecraft:diamond"));
}

#[test]
fn plugin_lifecycle_via_kernel_host_rolls_back_overrides() {
    struct ThirdPartyPlugin {
        recipe: Recipe,
    }
    impl Plugin for ThirdPartyPlugin {
        fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
            register_recipe_with_priority(ctx, 5, self.recipe.clone())
        }
    }

    let temp = std::env::temp_dir().join(format!(
        "qexed_recipe_lifecycle_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let mut host = PluginHost::new(&temp);
    let recipe_manifest = QexedRecipePlugin::manifest();
    let recipe_id = host
        .add_plugin(recipe_manifest, Box::new(QexedRecipePlugin::new()))
        .expect("add qexed.recipe");
    let third_manifest = PluginManifest::parse_toml("id = \"third.recipe\"\nversion = \"0.1.0\"\n")
        .expect("third manifest");
    let third_id = host
        .add_plugin(third_manifest, Box::new(ThirdPartyPlugin {
            recipe: make_custom_shaped("minecraft:stick", "minecraft:stick", &["##"]),
        }))
        .expect("add third party");

    host.enable(&recipe_id).expect("enable qexed.recipe");
    let shared = host.shared();
    let services = shared.services();
    assert!(services.get::<RecipeRegistry>().is_some());
    assert!(services.get::<dyn RecipeProvider>().is_some());
    assert_eq!(qexed_recipe::registry().map(|r| r.vanilla().len()), Some(2107));

    host.enable(&third_id).expect("enable third party");
    assert_eq!(
        qexed_recipe::active_registry()
            .recipe(&rl("minecraft:stick"))
            .and_then(|r| r.result)
            .map(|r| r.count),
        Some(1)
    );

    host.disable(&third_id).expect("disable third party");
    assert_eq!(
        qexed_recipe::active_registry()
            .effective_with_layer(&rl("minecraft:stick"))
            .map(|(_, layer)| layer),
        Some(RecipeLayer::VanillaStatic)
    );
    assert_eq!(
        qexed_recipe::active_registry()
            .recipe(&rl("minecraft:stick"))
            .and_then(|r| r.result)
            .map(|r| r.count),
        Some(4)
    );

    host.disable(&recipe_id).expect("disable qexed.recipe");
    assert!(host.shared().services().get::<RecipeRegistry>().is_none());
    let _ = std::fs::remove_dir_all(&temp);
}

#[test]
fn json_plugin_registration_and_config_events_toggle_layers() {
    struct JsonPlugin;
    impl Plugin for JsonPlugin {
        fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
            register_json_for_context(
                ctx,
                r##"{"demo:json_plugin":{"type":"minecraft:crafting_shapeless","ingredients":["minecraft:oak_planks"],"result":{"id":"minecraft:oak_button"}}}"##,
            )?;
            Ok(())
        }
    }

    let temp = std::env::temp_dir().join(format!("qexed_recipe_json_{}", std::process::id()));
    let mut host = PluginHost::new(&temp);
    let base = host
        .add_plugin(QexedRecipePlugin::manifest(), Box::new(QexedRecipePlugin::new()))
        .expect("add base");
    let json_plugin = host
        .add_plugin(
            PluginManifest::parse_toml("id = \"json.plugin\"\nversion = \"0.1.0\"\n").unwrap(),
            Box::new(JsonPlugin),
        )
        .expect("add json plugin");
    host.enable(&base).expect("enable base");
    host.enable(&json_plugin).expect("enable json plugin");

    let registry = qexed_recipe::active_registry();
    assert_eq!(registry.recipe(&rl("demo:json_plugin")).map(|r| r.id.as_str()), Some("demo:json_plugin".to_string()));
    assert_eq!(registry.json_count(), 1);

    // 核心 PluginConfigRead 热更新：关闭 JSON 层与静态层。
    let mut event = qexed_kernel::PluginConfigRead {
        plugin_id: qexed_recipe::PLUGIN_ID.to_string(),
        name: CONFIG_NAME.to_string(),
        content: Some(r##"{"vanilla_enabled":false,"json_layer_enabled":false,"strict_item_validation":true}"##.into()),
        error: None,
    };
    let handle = Arc::new(RwLock::new(RecipeConfig::default()));
    assert!(apply_config_event(&handle, &event));
    assert!(!handle.read().unwrap().vanilla_enabled);
    assert!(!handle.read().unwrap().json_layer_enabled);

    let gated = RecipeRegistry::with_config(handle.clone());
    assert_eq!(gated.count(), 0);
    gated.register_json_for_plugin(Some("pack"), r##"{"demo:x":{"type":"minecraft:stonecutting","ingredient":"minecraft:stone","result":{"id":"minecraft:stone_slab"}}}"##).expect("register");
    assert_eq!(gated.count(), 0);
    gated.register("plugin.z", make_custom_shaped("demo:y", "minecraft:stick", &["#"])).expect("plugin layer unaffected");
    assert_eq!(gated.count(), 1);

    event.content = Some(r##"{"vanilla_enabled":true,"json_layer_enabled":true}"##.into());
    assert!(apply_config_event(&handle, &event));
    assert_eq!(gated.count(), 2109); // 静态 2107 + JSON demo:x + 插件 demo:y
    assert!(gated.get("demo:x").is_some());
    assert!(gated.get("demo:y").is_some());

    host.disable(&json_plugin).expect("disable json plugin");
    assert_eq!(qexed_recipe::active_registry().json_count(), 0);
    let _ = std::fs::remove_dir_all(&temp);
}
