package com.qexed.entitylevel.api;

import org.bukkit.entity.Entity;

/** Minimal cross-plugin entity level service contract. */
public interface EntityLevelAPI {
    static EntityLevelAPI get() { return null; }
    int getDefaultLevel();
    int getLevel(Entity entity);
    void setLevel(Entity entity, int level);
    int addLevel(Entity entity, int delta);
    boolean hasLevel(Entity entity);
    void clearLevel(Entity entity);
}
