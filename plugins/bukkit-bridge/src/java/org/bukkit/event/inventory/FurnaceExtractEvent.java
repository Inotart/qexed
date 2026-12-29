package org.bukkit.event.inventory;

import org.bukkit.entity.Player;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired when a player takes a smelting result. */
public class FurnaceExtractEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Player player;
    private final org.bukkit.block.Block furnace;
    private final org.bukkit.Material itemType;
    private final int itemAmount;
    private final int exp;

    public FurnaceExtractEvent(Player player, org.bukkit.block.Block furnace,
                               org.bukkit.Material itemType, int itemAmount, int exp) {
        this.player = player;
        this.furnace = furnace;
        this.itemType = itemType;
        this.itemAmount = itemAmount;
        this.exp = exp;
    }

    public Player getPlayer() { return player; }
    public org.bukkit.block.Block getBlock() { return furnace; }
    public org.bukkit.Material getItemType() { return itemType; }
    public int getItemAmount() { return itemAmount; }
    public int getExpToDrop() { return exp; }
    public void setExpToDrop(int exp) { /* bridge-owned subset */ }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
