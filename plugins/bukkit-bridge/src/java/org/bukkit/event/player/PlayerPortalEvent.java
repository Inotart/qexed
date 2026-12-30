package org.bukkit.event.player;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: PlayerPortalEvent. */
public class PlayerPortalEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private org.bukkit.Location from;
    private org.bukkit.Location to;
    private boolean cancelled;
    public PlayerPortalEvent(org.bukkit.entity.Player player, org.bukkit.Location from, org.bukkit.Location to) {
        this.player = player;
        this.from = from;
        this.to = to;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public org.bukkit.Location getFrom() { return from; }
    public org.bukkit.Location getTo() { return to; }
    public void setTo(org.bukkit.Location to) { this.to = to; }
    public boolean isCancelled() { return cancelled; }
    public void setCancelled(boolean cancelled) { this.cancelled = cancelled; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
