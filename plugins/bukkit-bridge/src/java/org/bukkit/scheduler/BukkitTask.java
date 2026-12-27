package org.bukkit.scheduler;

import org.bukkit.plugin.Plugin;

/** Handle for a scheduled task. */
public interface BukkitTask {
    int getTaskId();
    Plugin getOwner();
    boolean isCancelled();
    void cancel();
    boolean isSync();
}
