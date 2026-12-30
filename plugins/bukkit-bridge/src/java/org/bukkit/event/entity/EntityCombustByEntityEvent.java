package org.bukkit.event.entity;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: EntityCombustByEntityEvent. */
public class EntityCombustByEntityEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Entity combuster;
    private final org.bukkit.entity.Entity entity;
    private final float duration;
    public EntityCombustByEntityEvent(org.bukkit.entity.Entity combuster, org.bukkit.entity.Entity entity, float duration) {
        this.combuster = combuster;
        this.entity = entity;
        this.duration = duration;
    }
    public org.bukkit.entity.Entity getCombuster() { return combuster; }
    public org.bukkit.entity.Entity getEntity() { return entity; }
    public float getDuration() { return duration; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
