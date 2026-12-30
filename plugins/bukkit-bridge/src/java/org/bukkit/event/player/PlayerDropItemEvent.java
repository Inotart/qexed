package org.bukkit.event.player;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: PlayerDropItemEvent. */
public class PlayerDropItemEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private final org.bukkit.entity.Item itemDrop;
    public PlayerDropItemEvent(org.bukkit.entity.Player player, org.bukkit.entity.Item itemDrop) {
        this.player = player;
        this.itemDrop = itemDrop;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public org.bukkit.entity.Item getItemDrop() { return itemDrop; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
