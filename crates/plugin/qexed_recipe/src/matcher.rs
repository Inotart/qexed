//! 合成网格匹配：shaped 平移裁剪、shapeless 多重集、cooking 输入判定。
//!
//! 语义与 26.4.1 `ShapedRecipe` / `ShapelessRecipe` 一致，并与既有
//! `qexed_play_world::crafting::Recipe::matches` 的网格约定保持兼容：
//! - shaped：裁剪 pattern 空白边后允许在任意尺寸 ≥ 配方尺寸的网格中平移；
//!   配方占用格外不得存在多余物品（除空白 pattern 空格）。
//! - shapeless：非空格子与原料多重集合必须一一对应（回溯匹配，兼容标签/任一原料）。

use std::collections::BTreeMap;

use crate::model::{Ingredient, Recipe, RecipeData, TagMatcher};

/// 网格空格表示（`""` 或 `minecraft:air`）。
#[must_use]
pub fn grid_slot_empty(item: &str) -> bool {
    item.is_empty() || item == "minecraft:air"
}

#[must_use]
pub fn match_shaped(
    pattern: &[String],
    key: &BTreeMap<char, Ingredient>,
    grid: &[&str],
    width: usize,
    height: usize,
    tags: &dyn TagMatcher,
) -> bool {
    if grid.len() < width * height || pattern.is_empty() {
        return false;
    }
    let row_len = pattern[0].chars().count();
    if row_len == 0 || pattern.iter().any(|row| row.chars().count() != row_len) {
        return false;
    }

    // 裁剪 pattern 四周空白边（原版 ShapedRecipe 构造时即执行 trim）。
    let mut min_x = row_len;
    let mut max_x = 0usize;
    let mut min_y = pattern.len();
    let mut max_y = 0usize;
    for (y, row) in pattern.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if ch != ' ' {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    if min_x > max_x || min_y > max_y {
        return false;
    }
    let pw = max_x - min_x + 1;
    let ph = max_y - min_y + 1;
    if pw > width || ph > height {
        return false;
    }

    let mut grid_ingredients: Vec<Option<&Ingredient>> = Vec::with_capacity(pw * ph);
    for y in min_y..=max_y {
        let row: Vec<char> = pattern[y].chars().collect();
        for x in min_x..=max_x {
            let ch = row[x];
            if ch == ' ' {
                grid_ingredients.push(None);
            } else {
                let Some(ingredient) = key.get(&ch) else {
                    return false;
                };
                grid_ingredients.push(Some(ingredient));
            }
        }
    }

    for y_offset in 0..=height - ph {
        for x_offset in 0..=width - pw {
            let mut matches = true;
            'outer: for y in 0..height {
                for x in 0..width {
                    let item = grid[y * width + x];
                    let filled = !grid_slot_empty(item);
                    let expected = y
                        .checked_sub(y_offset)
                        .filter(|ry| *ry < ph)
                        .zip(x.checked_sub(x_offset).filter(|rx| *rx < pw))
                        .and_then(|(ry, rx)| grid_ingredients[ry * pw + rx]);
                    match (filled, expected) {
                        (false, None) => {}
                        (true, Some(ingredient)) if ingredient.matches(item, tags) => {}
                        _ => {
                            matches = false;
                            break 'outer;
                        }
                    }
                }
            }
            if matches {
                return true;
            }
        }
    }
    false
}

/// 多重集回溯匹配：对 9 格以内的 shapeless 原料精确判定。
#[must_use]
pub fn match_shapeless(
    ingredients: &[Ingredient],
    grid: &[&str],
    tags: &dyn TagMatcher,
) -> bool {
    let available: Vec<&str> = grid
        .iter()
        .filter(|item| !grid_slot_empty(item))
        .copied()
        .collect();
    if available.len() != ingredients.len() {
        return false;
    }
    let mut used = vec![false; available.len()];
    assign_shapeless(ingredients, &available, &mut used, tags)
}

fn assign_shapeless(
    remaining: &[Ingredient],
    available: &[&str],
    used: &mut [bool],
    tags: &dyn TagMatcher,
) -> bool {
    let Some((first, rest)) = remaining.split_first() else {
        return true;
    };
    for (idx, item) in available.iter().enumerate() {
        if used[idx] || !first.matches(item, tags) {
            continue;
        }
        used[idx] = true;
        if assign_shapeless(rest, available, used, tags) {
            return true;
        }
        used[idx] = false;
    }
    false
}

/// 判断配方是否可由给定网格合成（仅 shaped / shapeless 参与网格匹配）。
#[must_use]
pub fn match_grid_recipe(
    recipe: &Recipe,
    grid: &[&str],
    width: usize,
    height: usize,
    tags: &dyn TagMatcher,
) -> bool {
    match &recipe.data {
        RecipeData::Shaped { pattern, key } => {
            match_shaped(pattern, key, grid, width, height, tags)
        }
        RecipeData::Shapeless { ingredients } => match_shapeless(ingredients, grid, tags),
        _ => false,
    }
}
