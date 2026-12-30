package org.bukkit.event.entity;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: ProjectileHitEvent. */
public class ProjectileHitEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Projectile entity;
    private final org.bukkit.entity.Entity hitEntity;
    private final org.bukkit.block.Block hitBlock;
    public ProjectileHitEvent(org.bukkit.entity.Projectile entity, org.bukkit.entity.Entity hitEntity, org.bukkit.block.Block hitBlock) {
        this.entity = entity;
        this.hitEntity = hitEntity;
        this.hitBlock = hitBlock;
    }
    public org.bukkit.entity.Projectile getEntity() { return entity; }
    public org.bukkit.entity.Entity getHitEntity() { return hitEntity; }
    public org.bukkit.block.Block getHitBlock() { return hitBlock; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
