package org.bukkit;

/** Minimal Bukkit GameRule stub for plugin class loading. */
public final class GameRule<T> {
    private final String name;
    private final Class<T> type;

    public GameRule(String name, Class<T> type) {
        this.name = name;
        this.type = type;
    }

    public String getName() { return name; }
    public Class<T> getType() { return type; }
}
