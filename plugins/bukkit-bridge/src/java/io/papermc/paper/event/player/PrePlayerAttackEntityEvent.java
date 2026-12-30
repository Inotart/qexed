package io.papermc.paper.event.player;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: PrePlayerAttackEntityEvent. */
public class PrePlayerAttackEntityEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private final org.bukkit.entity.Entity attacked;
    private boolean cancelled;
    public PrePlayerAttackEntityEvent(org.bukkit.entity.Player player, org.bukkit.entity.Entity attacked) {
        this.player = player;
        this.attacked = attacked;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public org.bukkit.entity.Entity getAttacked() { return attacked; }
    public boolean isCancelled() { return cancelled; }
    public void setCancelled(boolean cancelled) { this.cancelled = cancelled; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
