package org.bukkit.event.entity;

import org.bukkit.entity.Entity;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;
import org.bukkit.inventory.ItemStack;

/** Minimal bridge event: EntityShootBowEvent. */
public class EntityShootBowEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Entity entity;
    private final ItemStack bow;
    private Entity projectile;
    private final float force;
    public EntityShootBowEvent(Entity entity, ItemStack bow, Entity projectile, float force) {
        this.entity = entity;
        this.bow = bow;
        this.projectile = projectile;
        this.force = force;
    }
    public Entity getEntity() { return entity; }
    public ItemStack getBow() { return bow; }
    public Entity getProjectile() { return projectile; }
    public void setProjectile(Entity projectile) { this.projectile = projectile; }
    public float getForce() { return force; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
