package org.bukkit.event.entity;

import org.bukkit.entity.LivingEntity;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired when a living entity dies. */
public class EntityDeathEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final LivingEntity entity;
    private final String cause;

    public EntityDeathEvent(LivingEntity entity, String cause) {
        this.entity = entity;
        this.cause = cause == null ? "" : cause;
    }

    public LivingEntity getEntity() { return entity; }
    public String getCause() { return cause; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
