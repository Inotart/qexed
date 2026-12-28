package org.bukkit;

import java.util.Locale;

/** Minimal Material subset (namespaced ids are converted to upper snake case). */
public enum Material {
    AIR,
    STONE,
    COBBLESTONE,
    DIRT,
    GRASS_BLOCK,
    SAND,
    OAK_PLANKS,
    OAK_LOG,
    GLASS,
    WATER,
    LAVA,
    DIAMOND_SWORD,
    DIAMOND_PICKAXE,
    STICK,
    TORCH,
    CHEST,
    FURNACE,
    TNT,
    PLAYER_HEAD,
    UNKNOWN;

    public static Material matchMaterial(String name) {
        if (name == null || name.isBlank()) {
            return UNKNOWN;
        }
        String normalized = name.replace("minecraft:", "").toUpperCase(Locale.ROOT).replace('-', '_');
        for (Material value : values()) {
            if (value.name().equals(normalized)) {
                return value;
            }
        }
        return UNKNOWN;
    }

    public String key() {
        return "minecraft:" + name().toLowerCase(Locale.ROOT);
    }
}
