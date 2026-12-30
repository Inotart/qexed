package org.bukkit.event.player;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: PlayerItemHeldEvent. */
public class PlayerItemHeldEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private final int previousSlot;
    private final int newSlot;
    public PlayerItemHeldEvent(org.bukkit.entity.Player player, int previousSlot, int newSlot) {
        this.player = player;
        this.previousSlot = previousSlot;
        this.newSlot = newSlot;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public int getPreviousSlot() { return previousSlot; }
    public int getNewSlot() { return newSlot; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
