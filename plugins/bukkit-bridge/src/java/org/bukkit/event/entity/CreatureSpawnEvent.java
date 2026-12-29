package org.bukkit.event.entity;

import org.bukkit.entity.LivingEntity;
import org.bukkit.event.Cancellable;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired when a creature attempts to spawn. */
public class CreatureSpawnEvent extends Event implements Cancellable {
    private static final HandlerList HANDLERS = new HandlerList();
    private final LivingEntity entity;
    private final SpawnReason spawnReason;
    private boolean cancelled;

    public CreatureSpawnEvent(LivingEntity entity, SpawnReason spawnReason) {
        this.entity = entity;
        this.spawnReason = spawnReason == null ? SpawnReason.DEFAULT : spawnReason;
    }

    public enum SpawnReason {
        NATURAL,
        SPAWNER,
        EGG,
        SPAWN_EGG,
        COMMAND,
        DISPENSER,
        BLOCK_MOB_SPAWNER,
        BREEDING,
        BUILD_IRON_GOLEM,
        BUILD_SNOW_GOLEM,
        CURED,
        REINFORCEMENTS,
        SHEARED,
        SLIME_SPLIT,
        NETHER_PORTAL,
        END_PORTAL,
        LIGHTNING,
        RAID,
        PATROL,
        DROWNED,
        FISHING,
        BUCKET,
        STRAY,
        TRIAL_SPAWNER,
        DEFAULT
    }

    public LivingEntity getEntity() { return entity; }
    public SpawnReason getSpawnReason() { return spawnReason; }
    @Override public boolean isCancelled() { return cancelled; }
    @Override public void setCancelled(boolean cancel) { this.cancelled = cancel; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
