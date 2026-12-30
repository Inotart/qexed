package org.bukkit.inventory;

import org.bukkit.NamespacedKey;

/** Minimal CraftingRecipe/Recipe contract. */
public interface Recipe {
    NamespacedKey getKey();
    ItemStack getResult();
    boolean matches(ItemStack item);
}
