package org.bukkit.event.entity;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: ItemSpawnEvent. */
public class ItemSpawnEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Entity entity;
    public ItemSpawnEvent(org.bukkit.entity.Entity entity) {
        this.entity = entity;
    }
    public org.bukkit.entity.Entity getEntity() { return entity; }
    public org.bukkit.Location getLocation() { return entity == null ? null : entity.getLocation(); }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
