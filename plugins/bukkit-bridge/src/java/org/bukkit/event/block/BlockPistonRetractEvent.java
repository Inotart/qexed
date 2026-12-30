package org.bukkit.event.block;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: BlockPistonRetractEvent. */
public class BlockPistonRetractEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.block.Block block;
    private final org.bukkit.block.BlockFace direction;
    private final java.util.List<org.bukkit.block.Block> blocks;
    private final int length;
    private boolean cancelled;
    public BlockPistonRetractEvent(org.bukkit.block.Block block, org.bukkit.block.BlockFace direction, java.util.List<org.bukkit.block.Block> blocks, int length) {
        this.block = block;
        this.direction = direction;
        this.blocks = blocks;
        this.length = length;
    }
    public org.bukkit.block.Block getBlock() { return block; }
    public org.bukkit.block.BlockFace getDirection() { return direction; }
    public java.util.List<org.bukkit.block.Block> getBlocks() { return blocks; }
    public int getLength() { return length; }
    public boolean isCancelled() { return cancelled; }
    public void setCancelled(boolean cancelled) { this.cancelled = cancelled; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
