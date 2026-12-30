package org.bukkit.event;

/** Bukkit event priority ordering. */
public enum EventPriority {
    LOWEST(0), LOW(1), NORMAL(2), HIGH(3), HIGHEST(4), MONITOR(5);

    private final int value;

    EventPriority(int value) { this.value = value; }

    public int getValue() { return value; }
}
