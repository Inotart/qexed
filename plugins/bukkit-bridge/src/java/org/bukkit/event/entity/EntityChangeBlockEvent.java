package org.bukkit.event.entity;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: EntityChangeBlockEvent. */
public class EntityChangeBlockEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Entity entity;
    private final org.bukkit.block.Block block;
    private final org.bukkit.block.data.BlockData to;
    private boolean cancelled;
    public EntityChangeBlockEvent(org.bukkit.entity.Entity entity, org.bukkit.block.Block block, org.bukkit.block.data.BlockData to) {
        this.entity = entity;
        this.block = block;
        this.to = to;
    }
    public org.bukkit.entity.Entity getEntity() { return entity; }
    public org.bukkit.block.Block getBlock() { return block; }
    public org.bukkit.block.data.BlockData getTo() { return to; }
    public boolean isCancelled() { return cancelled; }
    public void setCancelled(boolean cancelled) { this.cancelled = cancelled; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
