package org.bukkit.event.player;

import org.bukkit.block.Block;
import org.bukkit.entity.Player;
import org.bukkit.event.Cancellable;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired when a player interacts with a block or air. */
public class PlayerInteractEvent extends Event implements Cancellable {
    private static final HandlerList HANDLERS = new HandlerList();

    public enum Action { LEFT_CLICK_BLOCK, RIGHT_CLICK_BLOCK, LEFT_CLICK_AIR, RIGHT_CLICK_AIR, PHYSICAL }

    private final Player player;
    private final Action action;
    private final Block clickedBlock;
    private boolean cancelled;

    public PlayerInteractEvent(Player player, Action action, Block clickedBlock) {
        this.player = player;
        this.action = action;
        this.clickedBlock = clickedBlock;
    }

    public Player getPlayer() { return player; }
    public Action getAction() { return action; }
    public Block getClickedBlock() { return clickedBlock; }
    @Override public boolean isCancelled() { return cancelled; }
    @Override public void setCancelled(boolean cancel) { this.cancelled = cancel; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
