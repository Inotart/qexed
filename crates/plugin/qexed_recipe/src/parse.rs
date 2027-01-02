//! 26.4.1 原版配方 JSON 解析（编译期静态表与运行期 JSON 层共用）。

use std::collections::BTreeMap;

use serde_json::Value;

use crate::model::{
    CookingKind, Ingredient, Recipe, RecipeCategory, RecipeData, RecipeError, RecipeKind,
    ResourceLocation, ResultItem,
};

const IGNORED_META_KEYS: [&str; 5] = ["type", "group", "category", "result", "show_notification"];

/// 解析一条原版配方 JSON；`id` 为配方资源位置（静态层取文件名，JSON 层取键或 `id` 字段）。
pub fn parse_recipe_json(id: &str, value: &Value) -> Result<Recipe, RecipeError> {
    let obj = value
        .as_object()
        .ok_or_else(|| RecipeError::InvalidJson("recipe must be a JSON object".to_string()))?;
    let recipe_id = obj
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or(id);
    let id = ResourceLocation::parse(recipe_id)?;

    let kind = obj
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| RecipeError::UnknownRecipeType("<missing>".to_string()))?
        .parse::<RecipeKind>()?;

    let category = match obj.get("category") {
        None | Some(Value::Null) => None,
        Some(Value::String(raw)) => Some(raw.parse::<RecipeCategory>()?),
        Some(_) => return Err(RecipeError::InvalidCategory("non-string category".to_string())),
    };

    let group = obj
        .get("group")
        .and_then(Value::as_str)
        .map(str::to_string);

    let result = parse_result(obj.get("result"), obj.get("output"))?;
    let data = parse_data(kind, obj)?;

    Ok(Recipe {
        id,
        kind,
        category,
        group,
        result,
        data,
    })
}

fn parse_result(result: Option<&Value>, output: Option<&Value>) -> Result<Option<ResultItem>, RecipeError> {
    let Some(value) = result.or(output) else {
        return Ok(None);
    };
    let obj = value
        .as_object()
        .ok_or_else(|| RecipeError::InvalidJson("result must be an object".to_string()))?;
    let Some(item) = obj.get("id").or_else(|| obj.get("item")).and_then(Value::as_str) else {
        return Ok(None);
    };
    let item = ResourceLocation::parse(item)?.as_str();
    let count = obj
        .get("count")
        .and_then(Value::as_i64)
        .unwrap_or(1)
        .max(1);
    let count = i32::try_from(count).unwrap_or(i32::MAX);
    Ok(Some(ResultItem { item, count }))
}

fn parse_data(kind: RecipeKind, obj: &serde_json::Map<String, Value>) -> Result<RecipeData, RecipeError> {
    let field = |name: &str| -> Result<Ingredient, RecipeError> {
        let value = obj
            .get(name)
            .ok_or_else(|| RecipeError::InvalidJson(format!("{} missing `{name}`", kind)))?;
        parse_ingredient(value)
    };

    match kind {
        RecipeKind::CraftingShaped => {
            let patterns: Vec<String> = obj
                .get("pattern")
                .and_then(Value::as_array)
                .ok_or_else(|| RecipeError::InvalidPattern("missing pattern array".to_string()))?
                .iter()
                .map(|row| {
                    row.as_str()
                        .map(str::to_string)
                        .ok_or_else(|| RecipeError::InvalidPattern("pattern row is not a string".to_string()))
                })
                .collect::<Result<_, _>>()?;
            let height = patterns.len();
            if !(1..=3).contains(&height) {
                return Err(RecipeError::InvalidPattern(format!("height {height} out of 1..=3")));
            }
            let width = patterns[0].chars().count();
            if !(1..=3).contains(&width) || patterns.iter().any(|row| row.chars().count() != width) {
                return Err(RecipeError::InvalidPattern("rows must be equal width 1..=3".to_string()));
            }
            let key_obj = obj
                .get("key")
                .and_then(Value::as_object)
                .ok_or_else(|| RecipeError::InvalidPattern("missing key object".to_string()))?;
            let mut key = BTreeMap::new();
            for (ch, value) in key_obj {
                let Some(ch) = ch.chars().next() else {
                    return Err(RecipeError::InvalidPattern("empty key char".to_string()));
                };
                if ch == ' ' || ch.is_control() || key.contains_key(&ch) {
                    return Err(RecipeError::DuplicateKey(ch));
                }
                key.insert(ch, parse_ingredient(value)?);
            }
            for row in &patterns {
                for ch in row.chars() {
                    if ch != ' ' && !key.contains_key(&ch) {
                        return Err(RecipeError::InvalidPattern(format!("pattern char `{ch}` not in key")));
                    }
                }
            }
            Ok(RecipeData::Shaped { pattern: patterns, key })
        }
        RecipeKind::CraftingShapeless => {
            let items = obj
                .get("ingredients")
                .and_then(Value::as_array)
                .ok_or_else(|| RecipeError::InvalidJson("missing ingredients array".to_string()))?
                .iter()
                .map(parse_ingredient)
                .collect::<Result<Vec<_>, _>>()?;
            if items.is_empty() || items.len() > 9 {
                return Err(RecipeError::InvalidIngredient(format!(
                    "shapeless ingredient count {} out of 1..=9",
                    items.len()
                )));
            }
            Ok(RecipeData::Shapeless { ingredients: items })
        }
        RecipeKind::Smelting | RecipeKind::Blasting | RecipeKind::Smoking | RecipeKind::CampfireCooking => {
            let cooking_time = obj
                .get("cookingtime")
                .or_else(|| obj.get("cooking_time"))
                .and_then(Value::as_i64)
                .unwrap_or(200)
                .max(1);
            let cooking_time = i32::try_from(cooking_time).unwrap_or(i32::MAX);
            let experience = obj
                .get("experience")
                .and_then(Value::as_f64)
                .unwrap_or(0.0)
                .clamp(0.0, 100.0) as f32;
            Ok(RecipeData::Cooking {
                kind: CookingKind::from_recipe_kind(kind).unwrap_or(CookingKind::Smelting),
                ingredient: field("ingredient")?,
                cooking_time,
                experience,
            })
        }
        RecipeKind::StoneCutting => Ok(RecipeData::StoneCutting {
            ingredient: field("ingredient")?,
        }),
        RecipeKind::SmithingTransform => Ok(RecipeData::SmithingTransform {
            template: field("template")?,
            base: field("base")?,
            addition: field("addition")?,
        }),
        RecipeKind::SmithingTrim => {
            let pattern = obj
                .get("pattern")
                .and_then(Value::as_str)
                .ok_or_else(|| RecipeError::InvalidJson("smithing_trim missing pattern".to_string()))?;
            Ok(RecipeData::SmithingTrim {
                template: field("template")?,
                base: field("base")?,
                addition: field("addition")?,
                pattern: ResourceLocation::parse(pattern)?.as_str(),
            })
        }
        RecipeKind::CraftingDye => Ok(RecipeData::Dye {
            target: field("target")?,
            dye: field("dye")?,
        }),
        RecipeKind::CraftingTransmute => {
            let material_count = obj
                .get("material_count")
                .and_then(Value::as_i64)
                .unwrap_or(1)
                .max(1);
            Ok(RecipeData::Transmute {
                input: field("input")?,
                material: field("material")?,
                material_count: i32::try_from(material_count).unwrap_or(i32::MAX),
                add_material_count_to_result: obj
                    .get("add_material_count_to_result")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            })
        }
        RecipeKind::CraftingImbue => Ok(RecipeData::Imbue {
            source: field("source")?,
            material: field("material")?,
        }),
        RecipeKind::CraftingDecoratedPot => Ok(RecipeData::DecoratedPot {
            front: field("front")?,
            back: field("back")?,
            left: field("left")?,
            right: field("right")?,
        }),
        RecipeKind::Brewing => {
            let output_item = obj
                .get("output")
                .and_then(extract_item_id)
                .map(|item| item.to_string());
            Ok(RecipeData::Brewing {
                input: field("input")?,
                reagent: field("reagent")?,
                output_item,
            })
        }
        kind @ (RecipeKind::CraftingSpecialBannerduplicate
        | RecipeKind::CraftingSpecialBookcloning
        | RecipeKind::CraftingSpecialFireworkRocket
        | RecipeKind::CraftingSpecialFireworkStar
        | RecipeKind::CraftingSpecialFireworkStarFade
        | RecipeKind::CraftingSpecialMapextending
        | RecipeKind::CraftingSpecialRepairitem
        | RecipeKind::CraftingSpecialShielddecoration) => {
            let mut slots = BTreeMap::new();
            for (name, value) in obj {
                if IGNORED_META_KEYS.contains(&name.as_str()) || name == "id" {
                    continue;
                }
                if name == "shapes" {
                    let shapes = value
                        .as_object()
                        .ok_or_else(|| RecipeError::InvalidJson("shapes must be an object".to_string()))?;
                    for (shape, ingredient) in shapes {
                        slots.insert(format!("shapes.{shape}"), parse_ingredient(ingredient)?);
                    }
                } else {
                    slots.insert(name.clone(), parse_ingredient(value)?);
                }
            }
            Ok(RecipeData::Special { kind, slots })
        }
    }
}

fn extract_item_id(value: &Value) -> Option<&str> {
    let obj = value.as_object()?;
    obj.get("item")
        .or_else(|| obj.get("id"))
        .and_then(Value::as_str)
}

/// 解析原版 ingredient 字段：字符串（物品 / `#标签`）、对象（`item`/`id`/`tag`）或数组（任一）。
pub fn parse_ingredient(value: &Value) -> Result<Ingredient, RecipeError> {
    match value {
        Value::String(raw) => {
            if let Some(tag) = raw.strip_prefix('#') {
                let parsed = ResourceLocation::parse(tag)?;
                Ok(Ingredient::Tag(format!("#{parsed}")))
            } else {
                Ok(Ingredient::Item(ResourceLocation::parse(raw)?.as_str()))
            }
        }
        Value::Object(obj) => {
            if let Some(item) = obj.get("item").or_else(|| obj.get("id")).and_then(Value::as_str) {
                return Ok(Ingredient::Item(ResourceLocation::parse(item)?.as_str()));
            }
            if let Some(tag) = obj.get("tag").and_then(Value::as_str) {
                let stripped = tag.strip_prefix('#').unwrap_or(tag);
                return Ok(Ingredient::Tag(format!(
                    "#{}",
                    ResourceLocation::parse(stripped)?
                )));
            }
            Err(RecipeError::InvalidIngredient(format!(
                "object without item/tag: {value}"
            )))
        }
        Value::Array(items) => {
            let mut flat = Vec::with_capacity(items.len());
            for item in items {
                match parse_ingredient(item)? {
                    Ingredient::AnyOf(nested) => flat.extend(nested),
                    other => flat.push(other),
                }
            }
            if flat.is_empty() {
                return Err(RecipeError::InvalidIngredient("empty ingredient array".to_string()));
            }
            Ok(Ingredient::AnyOf(flat))
        }
        _ => Err(RecipeError::InvalidIngredient(value.to_string())),
    }
}

/// 解析运行期 JSON 层：支持单条配方、ID→配方映射或配方数组。
pub fn parse_recipe_bundle(json: &str) -> Result<Vec<Recipe>, RecipeError> {
    let value: Value = serde_json::from_str(json)
        .map_err(|err| RecipeError::InvalidJson(err.to_string()))?;
    match value {
        Value::Object(map) => {
            if map.contains_key("type") {
                let id = map.get("id").and_then(Value::as_str).map(str::to_string);
                let id = id.ok_or_else(|| {
                    RecipeError::InvalidJson("single recipe missing `id`".to_string())
                })?;
                return Ok(vec![parse_recipe_json(&id, &Value::Object(map))?]);
            }
            map.iter()
                .map(|(id, recipe)| parse_recipe_json(id, recipe))
                .collect()
        }
        Value::Array(items) => items
            .iter()
            .map(|item| {
                let id = item
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| RecipeError::InvalidJson("array recipe missing `id`".to_string()))?;
                parse_recipe_json(id, item)
            })
            .collect(),
        _ => Err(RecipeError::InvalidJson(
            "expected recipe object, id map, or recipe array".to_string(),
        )),
    }
}
