package org.bukkit.event.entity;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: ProjectileLaunchEvent. */
public class ProjectileLaunchEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Projectile entity;
    public ProjectileLaunchEvent(org.bukkit.entity.Projectile entity) {
        this.entity = entity;
    }
    public org.bukkit.entity.Projectile getEntity() { return entity; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
