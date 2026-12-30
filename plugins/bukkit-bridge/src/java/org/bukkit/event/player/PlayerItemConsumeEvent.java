package org.bukkit.event.player;

import org.bukkit.entity.Entity;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;
import org.bukkit.inventory.ItemStack;

/** Minimal bridge event: PlayerItemConsumeEvent. */
public class PlayerItemConsumeEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private ItemStack item;
    public PlayerItemConsumeEvent(org.bukkit.entity.Player player, ItemStack item) {
        this.player = player;
        this.item = item;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public ItemStack getItem() { return item; }
    public void setItem(ItemStack item) { this.item = item; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
