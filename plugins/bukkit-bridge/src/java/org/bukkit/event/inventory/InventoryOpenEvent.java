package org.bukkit.event.inventory;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: InventoryOpenEvent. */
public class InventoryOpenEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.inventory.Inventory inventory;
    private final org.bukkit.entity.Player player;
    public InventoryOpenEvent(org.bukkit.inventory.Inventory inventory, org.bukkit.entity.Player player) {
        this.inventory = inventory;
        this.player = player;
    }
    public org.bukkit.inventory.Inventory getInventory() { return inventory; }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
