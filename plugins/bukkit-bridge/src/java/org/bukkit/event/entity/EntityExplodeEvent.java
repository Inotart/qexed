package org.bukkit.event.entity;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: EntityExplodeEvent. */
public class EntityExplodeEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Entity entity;
    private final org.bukkit.Location location;
    private final java.util.List<org.bukkit.block.Block> blocks;
    private float yield;
    private boolean cancelled;
    public EntityExplodeEvent(org.bukkit.entity.Entity entity, org.bukkit.Location location, java.util.List<org.bukkit.block.Block> blocks, float yield) {
        this.entity = entity;
        this.location = location;
        this.blocks = blocks;
        this.yield = yield;
    }
    public org.bukkit.entity.Entity getEntity() { return entity; }
    public org.bukkit.Location getLocation() { return location; }
    public java.util.List<org.bukkit.block.Block> blockList() { return blocks; }
    public float getYield() { return yield; }
    public void setYield(float yield) { this.yield = yield; }
    public boolean isCancelled() { return cancelled; }
    public void setCancelled(boolean cancelled) { this.cancelled = cancelled; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
