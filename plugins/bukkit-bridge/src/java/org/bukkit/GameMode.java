package org.bukkit;

/** Minimal GameMode subset. */
public enum GameMode {
    SURVIVAL(0), CREATIVE(1), ADVENTURE(2), SPECTATOR(3);

    private final int value;

    GameMode(int value) { this.value = value; }

    public int getValue() { return value; }

    public static GameMode fromId(int id) {
        for (GameMode mode : values()) {
            if (mode.value == id) return mode;
        }
        return SURVIVAL;
    }
}
