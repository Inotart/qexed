package org.bukkit.event.player;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: PlayerInteractEntityEvent. */
public class PlayerInteractEntityEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private final org.bukkit.entity.Entity rightClicked;
    private final org.bukkit.inventory.EquipmentSlot hand;
    private boolean cancelled;
    public PlayerInteractEntityEvent(org.bukkit.entity.Player player, org.bukkit.entity.Entity rightClicked, org.bukkit.inventory.EquipmentSlot hand) {
        this.player = player;
        this.rightClicked = rightClicked;
        this.hand = hand;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public org.bukkit.entity.Entity getRightClicked() { return rightClicked; }
    public org.bukkit.inventory.EquipmentSlot getHand() { return hand; }
    public boolean isCancelled() { return cancelled; }
    public void setCancelled(boolean cancelled) { this.cancelled = cancelled; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
