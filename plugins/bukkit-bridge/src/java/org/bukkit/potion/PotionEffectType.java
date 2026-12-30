package org.bukkit.potion;

import org.bukkit.NamespacedKey;

/** Minimal PotionEffectType handle. */
public class PotionEffectType {
    private final String name;
    private final int id;

    public PotionEffectType(String name, int id) { this.name = name; this.id = id; }
    public static PotionEffectType getByName(String name) { return new PotionEffectType(name, 0); }
    public static PotionEffectType getById(int id) { return new PotionEffectType("", id); }
    public String getName() { return name; }
    public int getId() { return id; }
    public NamespacedKey getKey() { return NamespacedKey.minecraft(name.toLowerCase()); }
    public boolean isInstant() { return false; }
}
