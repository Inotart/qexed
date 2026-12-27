package org.bukkit.event.entity;

import org.bukkit.entity.Entity;
import org.bukkit.event.Cancellable;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired when an entity takes damage. */
public class EntityDamageEvent extends Event implements Cancellable {
    private static final HandlerList HANDLERS = new HandlerList();

    public enum DamageCause { ENTITY_ATTACK, FALL, FIRE, LAVA, VOID, MAGIC, CUSTOM }

    private final Entity entity;
    private final DamageCause cause;
    private double damage;
    private boolean cancelled;

    public EntityDamageEvent(Entity entity, DamageCause cause, double damage) {
        this.entity = entity;
        this.cause = cause == null ? DamageCause.CUSTOM : cause;
        this.damage = damage;
    }

    public Entity getEntity() { return entity; }
    public DamageCause getCause() { return cause; }
    public double getDamage() { return damage; }
    public void setDamage(double damage) { this.damage = damage; }
    @Override public boolean isCancelled() { return cancelled; }
    @Override public void setCancelled(boolean cancel) { this.cancelled = cancel; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
