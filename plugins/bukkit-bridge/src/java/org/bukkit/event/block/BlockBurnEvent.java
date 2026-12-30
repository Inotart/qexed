package org.bukkit.event.block;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: BlockBurnEvent. */
public class BlockBurnEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.block.Block block;
    private final org.bukkit.block.Block igniter;
    private boolean cancelled;
    public BlockBurnEvent(org.bukkit.block.Block block, org.bukkit.block.Block igniter) {
        this.block = block;
        this.igniter = igniter;
    }
    public org.bukkit.block.Block getBlock() { return block; }
    public org.bukkit.block.Block getIgnitingBlock() { return igniter; }
    public boolean isCancelled() { return cancelled; }
    public void setCancelled(boolean cancelled) { this.cancelled = cancelled; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
