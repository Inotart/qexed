package org.bukkit.event.inventory;

import org.bukkit.entity.Player;
import org.bukkit.event.Cancellable;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired when a player clicks an inventory slot (MVP subset). */
public class InventoryClickEvent extends Event implements Cancellable {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Player player;
    private final int slot;
    private final int button;
    private boolean cancelled;

    public InventoryClickEvent(Player player, int slot, int button) {
        this.player = player;
        this.slot = slot;
        this.button = button;
    }

    public Player getWhoClicked() { return player; }
    public int getSlot() { return slot; }
    public int getRawSlot() { return slot; }
    public int getButton() { return button; }
    @Override public boolean isCancelled() { return cancelled; }
    @Override public void setCancelled(boolean cancel) { this.cancelled = cancel; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
