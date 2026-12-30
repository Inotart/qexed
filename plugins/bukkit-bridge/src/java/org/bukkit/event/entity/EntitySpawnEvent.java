package org.bukkit.event.entity;

import org.bukkit.entity.Entity;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;
import org.bukkit.inventory.ItemStack;

/** Minimal bridge event: EntitySpawnEvent. */
public class EntitySpawnEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Entity entity;
    public EntitySpawnEvent(Entity entity) {
        this.entity = entity;
    }
    public Entity getEntity() { return entity; }
    public org.bukkit.Location getLocation() { return entity == null ? null : entity.getLocation(); }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
