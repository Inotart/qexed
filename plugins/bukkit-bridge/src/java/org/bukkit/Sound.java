package org.bukkit;

/** Minimal Bukkit Sound enum subset. */
public enum Sound {
    ENTITY_EXPERIENCE_ORB_PICKUP,
    ENTITY_PLAYER_LEVEL_UP,
    BLOCK_NOTE_BLOCK_PLING,
    UI_BUTTON_CLICK,
    ENTITY_ITEM_PICKUP,
    BLOCK_CHEST_OPEN,
    ENTITY_PLAYER_BURP,
    AMBIENT_CAVE;

    public static Sound valueOf(String name, Sound fallback) {
        try { return valueOf(name); } catch (Exception ex) { return fallback; }
    }
}
