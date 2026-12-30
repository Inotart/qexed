package org.bukkit.event.player;

import org.bukkit.entity.Entity;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;
import org.bukkit.inventory.ItemStack;

/** Minimal bridge event: PlayerToggleFlightEvent. */
public class PlayerToggleFlightEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private final boolean flying;
    public PlayerToggleFlightEvent(org.bukkit.entity.Player player, boolean flying) {
        this.player = player;
        this.flying = flying;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public boolean isFlying() { return flying; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
