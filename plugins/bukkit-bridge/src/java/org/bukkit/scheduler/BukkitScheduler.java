package org.bukkit.scheduler;

import org.bukkit.plugin.Plugin;

/** Minimal Bukkit scheduler contract (ticks are driven by bridge dispatch/notify). */
public interface BukkitScheduler {
    int runTask(Plugin plugin, Runnable task);
    int runTaskLater(Plugin plugin, Runnable task, long delay);
    int runTaskTimer(Plugin plugin, Runnable task, long delay, long period);
    int runTaskAsynchronously(Plugin plugin, Runnable task);
    int runTaskLaterAsynchronously(Plugin plugin, Runnable task, long delay);
    int runTaskTimerAsynchronously(Plugin plugin, Runnable task, long delay, long period);
    void cancelTask(int taskId);
    void cancelTasks(Plugin plugin);
    void cancelAllTasks();
    boolean isCurrentlyRunning(int taskId);
}
