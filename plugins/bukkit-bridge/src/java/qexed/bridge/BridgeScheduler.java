package qexed.bridge;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.logging.Level;
import java.util.logging.Logger;
import org.bukkit.scheduler.BukkitTask;
import org.bukkit.plugin.Plugin;
import org.bukkit.scheduler.BukkitScheduler;
import org.bukkit.scheduler.BukkitTask;

/** Minimal tick-driven Bukkit scheduler (sync tasks on bridge thread, async on daemon pool). */
public final class BridgeScheduler implements BukkitScheduler {
    private static final class Task implements BukkitTask {
        private final int id;
        private final Plugin owner;
        private final Runnable runnable;
        private final boolean async;
        private long remaining;
        private final long period;
        private boolean cancelled;
        private boolean running;

        Task(int id, Plugin owner, Runnable runnable, long delay, long period, boolean async) {
            this.id = id;
            this.owner = owner;
            this.runnable = runnable;
            this.remaining = Math.max(0, delay);
            this.period = Math.max(0, period);
            this.async = async;
        }

        @Override public int getTaskId() { return id; }
        @Override public Plugin getOwner() { return owner; }
        @Override public boolean isCancelled() { return cancelled; }
        @Override public void cancel() { cancelled = true; }
        @Override public boolean isSync() { return !async; }
    }

    private final Bridge bridge;
    private final Map<Integer, Task> tasks = new LinkedHashMap<>();
    private final ExecutorService asyncPool = Executors.newCachedThreadPool(runnable -> {
        Thread thread = new Thread(runnable, "qexed-bukkit-bridge-async");
        thread.setDaemon(true);
        return thread;
    });
    private final Logger logger = Logger.getLogger("qexed.bridge.scheduler");
    private int nextId;
    private long currentTick;

    public BridgeScheduler(Bridge bridge) { this.bridge = bridge; }

    public long getCurrentTick() { return currentTick; }

    private BukkitTask schedule(Plugin plugin, Runnable runnable, long delay, long period, boolean async) {
        if (plugin == null || runnable == null) throw new IllegalArgumentException("plugin and task are required");
        int id = ++nextId;
        tasks.put(id, new Task(id, plugin, runnable, delay, period, async));
        return new BridgeBukkitTask(this, id, plugin, !async);
    }

    @Override public BukkitTask runTask(Plugin plugin, Runnable task) { return schedule(plugin, task, 0, 0, false); }
    @Override public BukkitTask runTaskLater(Plugin plugin, Runnable task, long delay) {
        return schedule(plugin, task, Math.max(1, delay), 0, false);
    }
    @Override public BukkitTask runTaskTimer(Plugin plugin, Runnable task, long delay, long period) {
        return schedule(plugin, task, delay, Math.max(1, period), false);
    }
    @Override public BukkitTask runTaskAsynchronously(Plugin plugin, Runnable task) {
        return schedule(plugin, task, 0, 0, true);
    }
    @Override public BukkitTask runTaskLaterAsynchronously(Plugin plugin, Runnable task, long delay) {
        return schedule(plugin, task, Math.max(1, delay), 0, true);
    }
    @Override public BukkitTask runTaskTimerAsynchronously(Plugin plugin, Runnable task, long delay, long period) {
        return schedule(plugin, task, delay, Math.max(1, period), true);
    }

    /** Advance one tick and run due tasks; called from dispatch batches and `notify("tick")`. */
    public synchronized void tick() {
        currentTick++;
        List<Task> due = new ArrayList<>();
        List<Task> expired = new ArrayList<>();
        for (Task task : tasks.values()) {
            if (task.cancelled) { expired.add(task); continue; }
            if (task.remaining > 0) task.remaining--;
            if (task.remaining <= 0) due.add(task);
        }
        for (Task task : expired) tasks.remove(task.id);
        for (Task task : due) {
            if (task.cancelled) continue;
            task.running = true;
            if (task.async) {
                asyncPool.submit(() -> {
                    try {
                        if (!task.cancelled) task.runnable.run();
                    } catch (Throwable ex) {
                        logger.log(Level.WARNING, "async task " + task.id + " failed", ex);
                    } finally {
                        task.running = false;
                    }
                });
            } else {
                try {
                    task.runnable.run();
                } catch (Throwable ex) {
                    logger.log(Level.WARNING, "sync task " + task.id + " failed", ex);
                } finally {
                    task.running = false;
                }
            }
            if (task.period > 0 && !task.cancelled) {
                task.remaining = task.period;
            } else {
                task.cancelled = true;
                tasks.remove(task.id);
            }
        }
    }

    public synchronized boolean isTaskRunning(int taskId) { return tasks.containsKey(taskId); }

    @Override public synchronized void cancelTask(int taskId) {
        Task task = tasks.get(taskId);
        if (task != null) task.cancel();
    }

    @Override public synchronized void cancelTasks(Plugin plugin) {
        for (Task task : tasks.values()) {
            if (task.owner == plugin) task.cancel();
        }
    }

    @Override public synchronized void cancelAllTasks() {
        for (Task task : tasks.values()) task.cancel();
        tasks.clear();
        asyncPool.shutdownNow();
    }

    @Override public synchronized boolean isCurrentlyRunning(int taskId) {
        Task task = tasks.get(taskId);
        return task != null && task.running && !task.cancelled;
    }
}
