package io.papermc.paper.threadedregions.scheduler;

import java.util.function.Consumer;
import org.bukkit.plugin.Plugin;

/** Folia RegionScheduler contract subset (Paper descriptor compatible). */
public interface RegionScheduler {
    ScheduledTask execute(Plugin plugin, org.bukkit.Location location, Consumer<ScheduledTask> task);
    ScheduledTask runDelayed(Plugin plugin, org.bukkit.Location location, Consumer<ScheduledTask> task, long delayTicks);
    ScheduledTask runAtFixedRate(Plugin plugin, org.bukkit.Location location, Consumer<ScheduledTask> task, long initialDelayTicks, long periodTicks);
    void execute(Plugin plugin, int chunkX, int chunkZ, Consumer<ScheduledTask> task);
    void runDelayed(Plugin plugin, int chunkX, int chunkZ, Consumer<ScheduledTask> task, long delayTicks);
    boolean isOwnedByCurrentRegion(Plugin plugin, org.bukkit.Location location);
    default void cancelTasks(Plugin plugin) { }
}
