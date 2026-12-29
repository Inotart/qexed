package org.bukkit.scheduler;

import org.bukkit.plugin.Plugin;

/** Minimal Bukkit scheduler contract (ticks are driven by bridge dispatch/notify). */
public interface BukkitScheduler {
    BukkitTask runTask(Plugin plugin, Runnable task);
    BukkitTask runTaskLater(Plugin plugin, Runnable task, long delay);
    BukkitTask runTaskTimer(Plugin plugin, Runnable task, long delay, long period);
    BukkitTask runTaskAsynchronously(Plugin plugin, Runnable task);
    BukkitTask runTaskLaterAsynchronously(Plugin plugin, Runnable task, long delay);
    BukkitTask runTaskTimerAsynchronously(Plugin plugin, Runnable task, long delay, long period);
    void cancelTask(int taskId);
    void cancelTasks(Plugin plugin);
    void cancelAllTasks();
    boolean isCurrentlyRunning(int taskId);
}
