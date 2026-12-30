package org.bukkit.event.player;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: PlayerInteractAtEntityEvent. */
public class PlayerInteractAtEntityEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private final org.bukkit.entity.Entity rightClicked;
    private final org.bukkit.util.Vector clickedPosition;
    private final org.bukkit.inventory.EquipmentSlot hand;
    public PlayerInteractAtEntityEvent(org.bukkit.entity.Player player, org.bukkit.entity.Entity rightClicked, org.bukkit.util.Vector clickedPosition, org.bukkit.inventory.EquipmentSlot hand) {
        this.player = player;
        this.rightClicked = rightClicked;
        this.clickedPosition = clickedPosition;
        this.hand = hand;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public org.bukkit.entity.Entity getRightClicked() { return rightClicked; }
    public org.bukkit.util.Vector getClickedPosition() { return clickedPosition; }
    public org.bukkit.inventory.EquipmentSlot getHand() { return hand; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
