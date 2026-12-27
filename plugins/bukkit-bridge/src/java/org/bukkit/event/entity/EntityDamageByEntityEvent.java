package org.bukkit.event.entity;

import org.bukkit.entity.Entity;
import org.bukkit.event.HandlerList;

/** Fired when an entity damages another entity. */
public class EntityDamageByEntityEvent extends EntityDamageEvent {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Entity damager;

    public EntityDamageByEntityEvent(Entity damager, Entity entity, DamageCause cause, double damage) {
        super(entity, cause, damage);
        this.damager = damager;
    }

    public Entity getDamager() { return damager; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
