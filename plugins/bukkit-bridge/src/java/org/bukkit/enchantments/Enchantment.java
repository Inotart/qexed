package org.bukkit.enchantments;

import org.bukkit.NamespacedKey;

/** Minimal Bukkit Enchantment handle. */
public class Enchantment {
    private final String name;
    private final int maxLevel;

    public Enchantment(String name, int maxLevel) { this.name = name; this.maxLevel = maxLevel; }

    public static Enchantment getByKey(NamespacedKey key) {
        return key == null ? null : new Enchantment(key.getKey(), 1);
    }

    public static Enchantment getByName(String name) { return new Enchantment(name, 1); }

    public String getName() { return name; }
    public NamespacedKey getKey() { return NamespacedKey.minecraft(name.toLowerCase()); }
    public int getMaxLevel() { return maxLevel; }
    public int getStartLevel() { return 1; }
    public boolean isCursed() { return false; }
}
