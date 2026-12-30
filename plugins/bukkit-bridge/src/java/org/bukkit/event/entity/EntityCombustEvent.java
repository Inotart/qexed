package org.bukkit.event.entity;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: EntityCombustEvent. */
public class EntityCombustEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    protected final org.bukkit.entity.Entity entity;
    protected float duration;
    protected boolean cancelled;
    public EntityCombustEvent(org.bukkit.entity.Entity entity, float duration) {
        this.entity = entity;
        this.duration = duration;
    }
    public org.bukkit.entity.Entity getEntity() { return entity; }
    public float getDuration() { return duration; }
    public void setDuration(float duration) { this.duration = duration; }
    public boolean isCancelled() { return cancelled; }
    public void setCancelled(boolean cancelled) { this.cancelled = cancelled; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
