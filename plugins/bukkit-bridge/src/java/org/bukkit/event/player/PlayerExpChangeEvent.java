package org.bukkit.event.player;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: PlayerExpChangeEvent. */
public class PlayerExpChangeEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private int amount;
    public PlayerExpChangeEvent(org.bukkit.entity.Player player, int amount) {
        this.player = player;
        this.amount = amount;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public int getAmount() { return amount; }
    public void setAmount(int amount) { this.amount = amount; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
