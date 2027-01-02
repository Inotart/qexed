//! 编译期从 26.4.1 官方导出的 `assets/vanilla/` 生成强类型静态配方表到 `$OUT_DIR`。
//!
//! 与 `qexed_protocol/build.rs` 同套路：生成物不入库，运行期经 `include!` 读取；
//! 与运行期 JSON/插件层互不冲突——静态层只作为只读底座。
//!
//! 数据源链路：`joined-26.4.1.jar` --(tools/gen_recipes.py --check)--> `assets/vanilla/`
//! --(本 build.rs + 共享 src/parse.rs)--> `$OUT_DIR/vanilla_recipes.rs`。

#[path = "src/model.rs"]
#[allow(dead_code)]
mod model;
#[path = "src/parse.rs"]
#[allow(dead_code)]
mod parse;

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use model::{Ingredient, RecipeData};
use serde_json::Value;

const OUT_RECIPES: &str = "vanilla_recipes.rs";
const OUT_TAGS: &str = "vanilla_tags.rs";

fn rerun_if_changed(path: impl std::fmt::Display) {
    use std::io::stdout;
    let mut out = stdout().lock();
    let _ = writeln!(out, "cargo:rerun-if-changed={path}");
}

#[derive(Default)]
struct Pool {
    strings: Vec<String>,
    string_index: BTreeMap<String, u16>,
    /// (name_or_start, len, flags): flags 0=item, 1=tag, 2=any-of。
    ingredients: Vec<(u32, u16, u8)>,
    simple_index: BTreeMap<(u16, u8), u16>,
    /// AnyOf 成员在 `ingredients` 中的下标（均为简单 item/tag 条目）。
    anyof_options: Vec<u16>,
    anyof_index: BTreeMap<Vec<u16>, u16>,
    patterns: Vec<u16>,
    slots: Vec<(u16, u32)>,
}

impl Pool {
    fn string(&mut self, value: &str) -> u16 {
        if let Some(&idx) = self.string_index.get(value) {
            return idx;
        }
        let idx = u16::try_from(self.strings.len()).expect("string pool exceeds u16");
        self.strings.push(value.to_string());
        self.string_index.insert(value.to_string(), idx);
        idx
    }

    fn simple(&mut self, string_idx: u16, flags: u8) -> u16 {
        let key = (string_idx, flags);
        if let Some(&idx) = self.simple_index.get(&key) {
            return idx;
        }
        let idx = u16::try_from(self.ingredients.len()).expect("ingredient pool exceeds u16");
        self.ingredients.push((u32::from(string_idx), 1, flags));
        self.simple_index.insert(key, idx);
        idx
    }

    fn flat_simple(&mut self, ingredient: &Ingredient) -> Vec<u16> {
        match ingredient {
            Ingredient::Item(item) => {
                let idx = self.string(item);
                vec![self.simple(idx, 0)]
            }
            Ingredient::Tag(tag) => {
                let idx = self.string(tag);
                vec![self.simple(idx, 1)]
            }
            Ingredient::AnyOf(options) => options
                .iter()
                .flat_map(|option| self.flat_simple(option))
                .collect(),
        }
    }

    fn ingredient(&mut self, ingredient: &Ingredient) -> u16 {
        match ingredient {
            Ingredient::Item(item) => {
                let idx = self.string(item);
                self.simple(idx, 0)
            }
            Ingredient::Tag(tag) => {
                let idx = self.string(tag);
                self.simple(idx, 1)
            }
            Ingredient::AnyOf(_) => {
                let indices = self.flat_simple(ingredient);
                let mut seen = BTreeSet::new();
                let indices: Vec<u16> = indices
                    .into_iter()
                    .filter(|idx| seen.insert(*idx))
                    .collect();
                if let Some(&idx) = self.anyof_index.get(&indices) {
                    return idx;
                }
                let idx = u16::try_from(self.ingredients.len()).expect("ingredient pool exceeds u16");
                let start = u32::try_from(self.anyof_options.len()).expect("any-of pool exceeds u32");
                let len = u16::try_from(indices.len()).expect("any-of length exceeds u16");
                self.anyof_options.extend_from_slice(&indices);
                self.ingredients.push((start, len, 2));
                self.anyof_index.insert(indices, idx);
                idx
            }
        }
    }

    fn slot(&mut self, key: &str, ingredient: Option<&Ingredient>) {
        let key_idx = self.string(key);
        let ingredient_idx = ingredient.map_or(u32::MAX, |ing| u32::from(self.ingredient(ing)));
        self.slots.push((key_idx, ingredient_idx));
    }
}

fn collect_json_files(dir: &Path, prefix: &str, keep_subdirs: bool) -> Vec<(String, PathBuf)> {
    let mut result = Vec::new();
    fn visit(dir: &Path, base: &Path, prefix: &str, keep_subdirs: bool, result: &mut Vec<(String, PathBuf)>) {
        let iter = fs::read_dir(dir)
            .unwrap_or_else(|err| panic!("cannot read {}: {err}", dir.display()));
        for entry in iter {
            let path = entry
                .unwrap_or_else(|err| panic!("bad dir entry in {}: {err}", dir.display()))
                .path();
            if path.is_dir() {
                visit(&path, base, prefix, keep_subdirs, result);
            } else if path.extension().is_some_and(|ext| ext == "json") {
                let relative = path.strip_prefix(base).expect("child of base").with_extension("");
                let relative = relative.to_string_lossy().replace('\\', "/");
                let id = if keep_subdirs {
                    relative
                } else {
                    path.file_stem().unwrap_or_default().to_string_lossy().to_string()
                };
                result.push((format!("{prefix}{id}"), path));
            }
        }
    }
    visit(dir, dir, prefix, keep_subdirs, &mut result);
    result.sort();
    result
}

fn resolve_tags(dir: &Path) -> Vec<(String, Vec<String>)> {
    let files = collect_json_files(dir, "minecraft:", true);
    let mut raw: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (tag, path) in &files {
        let text = fs::read_to_string(path)
            .unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display()));
        let value: Value = serde_json::from_str(&text)
            .unwrap_or_else(|err| panic!("invalid JSON {}: {err}", path.display()));
        let values = value
            .get("values")
            .and_then(Value::as_array)
            .unwrap_or_else(|| panic!("{} missing values array", path.display()));
        let mut entries = Vec::new();
        for item in values {
            let Some(raw_value) = item.as_str() else {
                panic!("{} has non-string tag value", path.display());
            };
            if let Some(child) = raw_value.strip_prefix('#') {
                entries.push(child.to_string());
            } else {
                entries.push(raw_value.to_string());
            }
        }
        raw.insert(tag.clone(), entries);
    }

    let mut result = Vec::with_capacity(files.len());
    for (tag, _) in files {
        let mut resolved = BTreeSet::new();
        let mut pending = vec![tag.clone()];
        let mut seen = BTreeSet::new();
        while let Some(current) = pending.pop() {
            if !seen.insert(current.clone()) {
                continue;
            }
            if let Some(values) = raw.get(&current) {
                for value in values {
                    if raw.contains_key(value) {
                        pending.push(value.clone());
                    } else {
                        resolved.insert(value.clone());
                    }
                }
            }
        }
        result.push((tag, resolved.into_iter().collect()));
    }
    result
}

fn write_u16_array(out: &mut impl Write, name: &str, values: &[u16]) {
    write!(out, "pub(crate) const {name}: &[u16] = &[").expect("write");
    for (i, value) in values.iter().enumerate() {
        if i % 24 == 0 {
            write!(out, "\n    ").expect("write");
        }
        write!(out, "{value}, ").expect("write");
    }
    writeln!(out, "\n];").expect("write");
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let assets = manifest_dir.join("assets/vanilla");
    let recipe_dir = assets.join("minecraft/recipe");
    let tag_dir = assets.join("minecraft/tags/item");
    let jar = manifest_dir.join(
        "../../protocol/qexed_protocol_test/headless_client/build/runtime-libs/26.4.1/joined-26.4.1.jar",
    );
    let items_tsv = manifest_dir.join("../../status/qexed_play_world/data/779/items.tsv");

    rerun_if_changed("build.rs");
    rerun_if_changed("tools/gen_recipes.py");
    rerun_if_changed("plugin.toml");
    rerun_if_changed("src/model.rs");
    rerun_if_changed("src/parse.rs");
    rerun_if_changed(assets.join("manifest.json").display());
    rerun_if_changed(recipe_dir.display());
    rerun_if_changed(tag_dir.display());
    rerun_if_changed(jar.display());
    rerun_if_changed(items_tsv.display());

    let manifest_text = fs::read_to_string(assets.join("manifest.json"))
        .expect("assets/vanilla/manifest.json missing; run tools/gen_recipes.py");
    let manifest: Value = serde_json::from_str(&manifest_text).expect("invalid manifest.json");
    let sha256 = manifest
        .get("sha256")
        .and_then(Value::as_str)
        .expect("manifest missing sha256");

    let files = collect_json_files(&recipe_dir, "minecraft:", false);
    assert!(!files.is_empty(), "no vanilla recipe JSON in {}", recipe_dir.display());

    let mut pool = Pool::default();
    let mut parsed = Vec::with_capacity(files.len());
    for (id, path) in &files {
        let text = fs::read_to_string(path)
            .unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display()));
        let value: Value = serde_json::from_str(&text)
            .unwrap_or_else(|err| panic!("invalid recipe JSON {}: {err}", path.display()));
        let recipe = parse::parse_recipe_json(id, &value)
            .unwrap_or_else(|err| panic!("failed to parse {}: {err}", path.display()));
        parsed.push(recipe);
    }

    let mut static_recipes = Vec::with_capacity(parsed.len());
    let mut type_counts = [0u16; 22];
    let mut output_pairs: Vec<(String, String, u16)> = Vec::new();

    for (recipe_index, recipe) in parsed.iter().enumerate() {
        let idx = u16::try_from(recipe_index).expect("recipe count exceeds u16");
        type_counts[recipe.kind.index()] += 1;
        let id_idx = pool.string(&recipe.id.as_str());
        let category_idx = recipe
            .category
            .map_or(255u8, |category| category.index() as u8);
        let group_idx = recipe
            .group
            .as_ref()
            .map_or(u16::MAX, |group| pool.string(group));
        let (result_item, result_count) = match &recipe.result {
            Some(result) => (
                pool.string(&result.item),
                u16::try_from(result.count.clamp(1, u16::MAX as i32)).unwrap_or(u16::MAX),
            ),
            None => (u16::MAX, 0),
        };
        if let Some(item) = recipe.output_item() {
            output_pairs.push((item.to_string(), recipe.id.as_str(), idx));
        }

        let mut cooking_time = 0u16;
        let mut experience_bits = 0u32;
        let mut extra = u16::MAX;
        let mut flags = 0u8;
        let mut pattern_start = u16::MAX;
        let mut pattern_len = 0u8;
        let slots_start = u32::try_from(pool.slots.len()).expect("slots exceed u32");
        let mut slots_len = 0u16;

        let mut push_slot = |key: &str, ingredient: Option<&Ingredient>, pool: &mut Pool| {
            pool.slot(key, ingredient);
            slots_len += 1;
        };

        match &recipe.data {
            RecipeData::Shaped { pattern, key } => {
                pattern_start =
                    u16::try_from(pool.patterns.len()).expect("pattern pool exceeds u16");
                pattern_len = pattern.len() as u8;
                for row in pattern {
                    let idx = pool.string(row);
                    pool.patterns.push(idx);
                }
                for (ch, ingredient) in key {
                    push_slot(&ch.to_string(), Some(ingredient), &mut pool);
                }
            }
            RecipeData::Shapeless { ingredients } => {
                for ingredient in ingredients {
                    push_slot("ingredient", Some(ingredient), &mut pool);
                }
            }
            RecipeData::Cooking {
                ingredient,
                cooking_time: ticks,
                experience,
                ..
            } => {
                cooking_time =
                    u16::try_from((*ticks).clamp(0, u16::MAX as i32)).unwrap_or(u16::MAX);
                experience_bits = experience.to_bits();
                push_slot("ingredient", Some(ingredient), &mut pool);
            }
            RecipeData::StoneCutting { ingredient } => {
                push_slot("ingredient", Some(ingredient), &mut pool);
            }
            RecipeData::SmithingTransform {
                template,
                base,
                addition,
            } => {
                push_slot("template", Some(template), &mut pool);
                push_slot("base", Some(base), &mut pool);
                push_slot("addition", Some(addition), &mut pool);
            }
            RecipeData::SmithingTrim {
                template,
                base,
                addition,
                pattern,
            } => {
                extra = pool.string(pattern);
                push_slot("template", Some(template), &mut pool);
                push_slot("base", Some(base), &mut pool);
                push_slot("addition", Some(addition), &mut pool);
            }
            RecipeData::Dye { target, dye } => {
                push_slot("target", Some(target), &mut pool);
                push_slot("dye", Some(dye), &mut pool);
            }
            RecipeData::Transmute {
                input,
                material,
                material_count,
                add_material_count_to_result,
            } => {
                extra =
                    u16::try_from((*material_count).clamp(0, u16::MAX as i32)).unwrap_or(u16::MAX);
                flags |= u8::from(*add_material_count_to_result);
                push_slot("input", Some(input), &mut pool);
                push_slot("material", Some(material), &mut pool);
            }
            RecipeData::Imbue { source, material } => {
                push_slot("source", Some(source), &mut pool);
                push_slot("material", Some(material), &mut pool);
            }
            RecipeData::DecoratedPot {
                front,
                back,
                left,
                right,
            } => {
                push_slot("front", Some(front), &mut pool);
                push_slot("back", Some(back), &mut pool);
                push_slot("left", Some(left), &mut pool);
                push_slot("right", Some(right), &mut pool);
            }
            RecipeData::Special { slots, .. } => {
                for (name, ingredient) in slots {
                    push_slot(name, Some(ingredient), &mut pool);
                }
            }
            RecipeData::Brewing {
                input,
                reagent,
                output_item,
            } => {
                push_slot("input", Some(input), &mut pool);
                push_slot("reagent", Some(reagent), &mut pool);
                if let Some(item) = output_item {
                    push_slot("output", Some(&Ingredient::Item(item.clone())), &mut pool);
                }
            }
        }
        static_recipes.push(format!(
            "    StaticRecipe {{ id: {id_idx}, kind: {}, category: {category_idx}, group: {group_idx}, \
             result_item: {result_item}, result_count: {result_count}, cooking_time: {cooking_time}, \
             experience_bits: {experience_bits}, extra: {extra}, flags: {flags}, \
             pattern_start: {pattern_start}, pattern_len: {pattern_len}, \
             slots_start: {slots_start}, slots_len: {slots_len} }},",
            recipe.kind.index()
        ));
    }

    output_pairs.sort();
    let by_output: Vec<u16> = output_pairs.iter().map(|(_, _, idx)| *idx).collect();
    let tags = resolve_tags(&tag_dir);

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let recipes_path = out_dir.join(OUT_RECIPES);
    let mut out = BufWriter::new(File::create(&recipes_path).expect("create vanilla_recipes.rs"));

    writeln!(out, "// @generated by qexed_recipe/build.rs; do not edit.").expect("write");
    writeln!(out, "// source: {sha256}").expect("write");
    writeln!(
        out,
        "pub(crate) const VANILLA_MANIFEST: VanillaManifest = VanillaManifest {{ \
         recipe_count: {}, tag_count: {}, type_count: 22, sha256: {sha256:?} }};",
        static_recipes.len(),
        tags.len()
    )
    .expect("write");

    writeln!(out, "pub(crate) const VANILLA_STRINGS: &[&str] = &[").expect("write");
    for value in &pool.strings {
        writeln!(out, "    {value:?},").expect("write");
    }
    writeln!(out, "];").expect("write");

    writeln!(out, "pub(crate) const VANILLA_INGREDIENTS: &[StaticIngredient] = &[")
        .expect("write");
    for (name, len, flags) in &pool.ingredients {
        writeln!(out, "    StaticIngredient {{ name: {name}, len: {len}, flags: {flags} }},")
            .expect("write");
    }
    writeln!(out, "];").expect("write");

    writeln!(out, "pub(crate) const VANILLA_INGREDIENT_OPTIONS: &[u16] = &[")
        .expect("write");
    for (i, option) in pool.anyof_options.iter().enumerate() {
        if i % 24 == 0 {
            write!(out, "\n    ").expect("write");
        }
        write!(out, "{option}, ").expect("write");
    }
    writeln!(out, "\n];").expect("write");

    write_u16_array(&mut out, "VANILLA_PATTERN", &pool.patterns);

    writeln!(out, "pub(crate) const VANILLA_SLOTS: &[StaticSlot] = &[").expect("write");
    for (key, ingredient) in &pool.slots {
        writeln!(out, "    StaticSlot {{ key: {key}, ingredient: {ingredient} }},").expect("write");
    }
    writeln!(out, "];").expect("write");

    writeln!(out, "pub(crate) const VANILLA_RECIPES: &[StaticRecipe] = &[").expect("write");
    for line in &static_recipes {
        writeln!(out, "{line}").expect("write");
    }
    writeln!(out, "];").expect("write");

    writeln!(out, "pub(crate) const VANILLA_TYPE_COUNTS: &[u16; 22] = &[").expect("write");
    for count in type_counts {
        writeln!(out, "    {count},").expect("write");
    }
    writeln!(out, "];").expect("write");

    write_u16_array(&mut out, "VANILLA_BY_OUTPUT", &by_output);
    out.flush().expect("flush vanilla_recipes.rs");

    let tags_path = out_dir.join(OUT_TAGS);
    let mut tags_out = BufWriter::new(File::create(&tags_path).expect("create vanilla_tags.rs"));
    writeln!(tags_out, "// @generated by qexed_recipe/build.rs; do not edit.").expect("write");
    writeln!(tags_out, "pub(crate) const VANILLA_TAGS: &[(&str, &[&str])] = &[").expect("write");
    for (tag, items) in &tags {
        write!(tags_out, "    ({tag:?}, &[").expect("write");
        for (i, item) in items.iter().enumerate() {
            if i > 0 {
                write!(tags_out, ", ").expect("write");
            }
            write!(tags_out, "{item:?}").expect("write");
        }
        writeln!(tags_out, "]),").expect("write");
    }
    writeln!(tags_out, "];").expect("write");
    tags_out.flush().expect("flush vanilla_tags.rs");
}
