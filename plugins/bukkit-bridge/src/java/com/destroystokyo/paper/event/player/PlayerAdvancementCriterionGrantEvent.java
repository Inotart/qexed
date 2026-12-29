package com.destroystokyo.paper.event.player;

import org.bukkit.entity.Player;
import org.bukkit.event.Cancellable;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Paper PlayerAdvancementCriterionGrantEvent stub for plugin class loading. */
public class PlayerAdvancementCriterionGrantEvent extends Event implements Cancellable {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Player player;
    private final String advancement;
    private final String criterion;
    private boolean cancelled;

    public PlayerAdvancementCriterionGrantEvent(Player player, String advancement, String criterion) {
        this.player = player;
        this.advancement = advancement;
        this.criterion = criterion;
    }

    public Player getPlayer() { return player; }
    public String getAdvancement() { return advancement; }
    public String getCriterion() { return criterion; }
    @Override public boolean isCancelled() { return cancelled; }
    @Override public void setCancelled(boolean cancel) { this.cancelled = cancel; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
