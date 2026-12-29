package org.bukkit.scheduler;

import org.bukkit.plugin.Plugin;

/** Handle for a scheduled task. */
public interface BukkitTask extends io.papermc.paper.threadedregions.scheduler.ScheduledTask {
    int getTaskId();
    Plugin getOwner();
    boolean isSync();

    @Override boolean isCancelled();
    @Override void cancel();

    @Override default boolean isRunning() { return !isCancelled(); }
}
