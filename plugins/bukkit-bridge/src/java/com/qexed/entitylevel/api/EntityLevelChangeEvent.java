package com.qexed.entitylevel.api;

import org.bukkit.entity.Entity;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired when an entity's level changes. */
public class EntityLevelChangeEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Entity entity;
    private final int oldLevel;
    private final int newLevel;

    public EntityLevelChangeEvent(Entity entity, int oldLevel, int newLevel) {
        this.entity = entity;
        this.oldLevel = oldLevel;
        this.newLevel = newLevel;
    }

    public Entity getEntity() { return entity; }
    public int getOldLevel() { return oldLevel; }
    public int getNewLevel() { return newLevel; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
