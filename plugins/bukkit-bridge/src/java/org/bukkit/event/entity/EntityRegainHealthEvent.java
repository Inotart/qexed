package org.bukkit.event.entity;

import org.bukkit.entity.Entity;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;
import org.bukkit.inventory.ItemStack;

/** Minimal bridge event: EntityRegainHealthEvent. */
public class EntityRegainHealthEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Entity entity;
    private double amount;
    private final RegainReason reason;
    public EntityRegainHealthEvent(Entity entity, double amount, RegainReason reason) {
        this.entity = entity;
        this.amount = amount;
        this.reason = reason;
    }
    public Entity getEntity() { return entity; }
    public double getAmount() { return amount; }
    public void setAmount(double amount) { this.amount = amount; }
    public RegainReason getRegainReason() { return reason; }
    public enum RegainReason { SATIATED, REGEN, MAGIC, WITHER, DAMAGE, UNKNOWN }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
