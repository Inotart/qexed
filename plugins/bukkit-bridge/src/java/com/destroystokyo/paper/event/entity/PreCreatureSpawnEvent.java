package com.destroystokyo.paper.event.entity;

import org.bukkit.entity.LivingEntity;
import org.bukkit.event.Cancellable;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;
import org.bukkit.event.entity.CreatureSpawnEvent;

/** Paper PreCreatureSpawnEvent stub for plugin class loading. */
public class PreCreatureSpawnEvent extends Event implements Cancellable {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.Location location;
    private final org.bukkit.entity.EntityType type;
    private final CreatureSpawnEvent.SpawnReason reason;
    private boolean cancelled;

    public PreCreatureSpawnEvent(org.bukkit.Location location, org.bukkit.entity.EntityType type,
                                 CreatureSpawnEvent.SpawnReason reason, boolean shouldSpawn) {
        this.location = location;
        this.type = type;
        this.reason = reason;
        this.cancelled = !shouldSpawn;
    }

    public org.bukkit.Location getLocation() { return location; }
    public org.bukkit.entity.EntityType getType() { return type; }
    public CreatureSpawnEvent.SpawnReason getReason() { return reason; }
    @Override public boolean isCancelled() { return cancelled; }
    @Override public void setCancelled(boolean cancel) { this.cancelled = cancel; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
