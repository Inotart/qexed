package org.bukkit.event.block;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: BlockIgniteEvent. */
public class BlockIgniteEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.block.Block block;
    private final IgniteCause cause;
    private final org.bukkit.entity.Entity ignitingEntity;
    private final org.bukkit.block.Block ignitingBlock;
    private boolean cancelled;
    public BlockIgniteEvent(org.bukkit.block.Block block, IgniteCause cause, org.bukkit.entity.Entity ignitingEntity, org.bukkit.block.Block ignitingBlock) {
        this.block = block;
        this.cause = cause;
        this.ignitingEntity = ignitingEntity;
        this.ignitingBlock = ignitingBlock;
    }
    public org.bukkit.block.Block getBlock() { return block; }
    public IgniteCause getCause() { return cause; }
    public org.bukkit.entity.Entity getIgnitingEntity() { return ignitingEntity; }
    public org.bukkit.block.Block getIgnitingBlock() { return ignitingBlock; }
    public boolean isCancelled() { return cancelled; }
    public void setCancelled(boolean cancelled) { this.cancelled = cancelled; }
    public enum IgniteCause { SPARK, FLINT_AND_STEEL, LAVA, FIREBALL, ARROW, ENDER_CRYSTAL, EXPLOSION, FIREWORK, LIGHTNING }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
