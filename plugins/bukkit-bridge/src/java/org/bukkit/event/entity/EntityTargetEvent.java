package org.bukkit.event.entity;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: EntityTargetEvent. */
public class EntityTargetEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Entity entity;
    private org.bukkit.entity.Entity target;
    private final TargetReason reason;
    private boolean cancelled;
    public EntityTargetEvent(org.bukkit.entity.Entity entity, org.bukkit.entity.Entity target, TargetReason reason) {
        this.entity = entity;
        this.target = target;
        this.reason = reason;
    }
    public org.bukkit.entity.Entity getEntity() { return entity; }
    public org.bukkit.entity.Entity getTarget() { return target; }
    public void setTarget(org.bukkit.entity.Entity target) { this.target = target; }
    public TargetReason getReason() { return reason; }
    public boolean isCancelled() { return cancelled; }
    public void setCancelled(boolean cancelled) { this.cancelled = cancelled; }
    public enum TargetReason { CLOSEST_PLAYER, TARGET_CANCELLED, PLAYER_ATTACKED, DEFEND_VILLAGE, PIGLIN_ATTACKED, UNKNOWN }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
