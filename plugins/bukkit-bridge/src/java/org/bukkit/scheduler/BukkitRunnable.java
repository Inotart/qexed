package org.bukkit.scheduler;

import org.bukkit.plugin.Plugin;

/** BukkitRunnable convenience base class backed by BukkitScheduler. */
public abstract class BukkitRunnable implements Runnable {
    private BukkitTask task;

    private BukkitTask schedule(BukkitTask created) {
        task = created;
        return created;
    }

    public final synchronized BukkitTask runTask(Plugin plugin) {
        return schedule(plugin.getServer().getScheduler().runTask(plugin, this));
    }

    public final synchronized BukkitTask runTaskLater(Plugin plugin, long delay) {
        return schedule(plugin.getServer().getScheduler().runTaskLater(plugin, this, delay));
    }

    public final synchronized BukkitTask runTaskTimer(Plugin plugin, long delay, long period) {
        return schedule(plugin.getServer().getScheduler().runTaskTimer(plugin, this, delay, period));
    }

    public final synchronized BukkitTask runTaskAsynchronously(Plugin plugin) {
        return schedule(plugin.getServer().getScheduler().runTaskAsynchronously(plugin, this));
    }

    public final synchronized BukkitTask runTaskLaterAsynchronously(Plugin plugin, long delay) {
        return schedule(plugin.getServer().getScheduler().runTaskLaterAsynchronously(plugin, this, delay));
    }

    public final synchronized BukkitTask runTaskTimerAsynchronously(Plugin plugin, long delay, long period) {
        return schedule(plugin.getServer().getScheduler().runTaskTimerAsynchronously(plugin, this, delay, period));
    }

    public final synchronized void cancel() {
        if (task != null) task.cancel();
    }

    public final synchronized int getTaskId() { return task == null ? -1 : task.getTaskId(); }
    public final synchronized boolean isCancelled() { return task == null || task.isCancelled(); }
}
