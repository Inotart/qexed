package org.bukkit.event.block;

import org.bukkit.block.Block;
import org.bukkit.entity.Player;
import org.bukkit.event.Cancellable;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired when a player places a block. */
public class BlockPlaceEvent extends Event implements Cancellable {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Player player;
    private final Block block;
    private final Block placedAgainst;
    private boolean cancelled;

    public BlockPlaceEvent(Player player, Block block, Block placedAgainst) {
        this.player = player;
        this.block = block;
        this.placedAgainst = placedAgainst;
    }

    public Player getPlayer() { return player; }
    public Block getBlock() { return block; }
    public Block getBlockPlaced() { return block; }
    public Block getAgainstBlock() { return placedAgainst; }
    @Override public boolean isCancelled() { return cancelled; }
    @Override public void setCancelled(boolean cancel) { this.cancelled = cancel; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
