package org.bukkit.event.player;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: PlayerArmorStandManipulateEvent. */
public class PlayerArmorStandManipulateEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private final org.bukkit.entity.ArmorStand armorStand;
    private final org.bukkit.inventory.ItemStack playerItem;
    private final org.bukkit.inventory.ItemStack armorStandItem;
    private final org.bukkit.inventory.EquipmentSlot slot;
    private boolean cancelled;
    public PlayerArmorStandManipulateEvent(org.bukkit.entity.Player player, org.bukkit.entity.ArmorStand armorStand, org.bukkit.inventory.ItemStack playerItem, org.bukkit.inventory.ItemStack armorStandItem, org.bukkit.inventory.EquipmentSlot slot) {
        this.player = player;
        this.armorStand = armorStand;
        this.playerItem = playerItem;
        this.armorStandItem = armorStandItem;
        this.slot = slot;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public org.bukkit.entity.ArmorStand getRightClicked() { return armorStand; }
    public org.bukkit.inventory.ItemStack getPlayerItem() { return playerItem; }
    public org.bukkit.inventory.ItemStack getArmorStandItem() { return armorStandItem; }
    public org.bukkit.inventory.EquipmentSlot getSlot() { return slot; }
    public boolean isCancelled() { return cancelled; }
    public void setCancelled(boolean cancelled) { this.cancelled = cancelled; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
