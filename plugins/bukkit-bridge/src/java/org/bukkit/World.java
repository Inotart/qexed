package org.bukkit;

/** Minimal world facade; no NMS or CraftBukkit internals. */
public interface World {
    String getName();
    Location getSpawnLocation();
}
