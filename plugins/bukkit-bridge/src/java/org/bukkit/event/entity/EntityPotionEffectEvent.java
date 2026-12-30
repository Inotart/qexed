package org.bukkit.event.entity;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: EntityPotionEffectEvent. */
public class EntityPotionEffectEvent extends Event implements org.bukkit.event.Cancellable {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Entity entity;
    private final org.bukkit.potion.PotionEffect oldEffect;
    private final org.bukkit.potion.PotionEffect newEffect;
    private final Action action;
    private final Cause cause;
    private boolean cancelled;
    public EntityPotionEffectEvent(org.bukkit.entity.Entity entity, org.bukkit.potion.PotionEffect oldEffect, org.bukkit.potion.PotionEffect newEffect, Action action, Cause cause) {
        this.entity = entity;
        this.oldEffect = oldEffect;
        this.newEffect = newEffect;
        this.action = action;
        this.cause = cause;
    }
    public org.bukkit.entity.Entity getEntity() { return entity; }
    public org.bukkit.potion.PotionEffect getOldEffect() { return oldEffect; }
    public org.bukkit.potion.PotionEffect getNewEffect() { return newEffect; }
    public Action getAction() { return action; }
    public Cause getCause() { return cause; }
    @Override public boolean isCancelled() { return cancelled; }
    @Override public void setCancelled(boolean cancelled) { this.cancelled = cancelled; }
    public enum Action { ADDED, CHANGED, REMOVED }
    public enum Cause { PLUGIN, POTION, BEACON, COMMAND, UNKNOWN }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
