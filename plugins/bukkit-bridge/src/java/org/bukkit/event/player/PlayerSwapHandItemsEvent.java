package org.bukkit.event.player;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: PlayerSwapHandItemsEvent. */
public class PlayerSwapHandItemsEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private org.bukkit.inventory.ItemStack mainHandItem;
    private org.bukkit.inventory.ItemStack offHandItem;
    public PlayerSwapHandItemsEvent(org.bukkit.entity.Player player, org.bukkit.inventory.ItemStack mainHandItem, org.bukkit.inventory.ItemStack offHandItem) {
        this.player = player;
        this.mainHandItem = mainHandItem;
        this.offHandItem = offHandItem;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public org.bukkit.inventory.ItemStack getMainHandItem() { return mainHandItem; }
    public org.bukkit.inventory.ItemStack getOffHandItem() { return offHandItem; }
    public void setMainHandItem(org.bukkit.inventory.ItemStack item) { mainHandItem = item; }
    public void setOffHandItem(org.bukkit.inventory.ItemStack item) { offHandItem = item; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
