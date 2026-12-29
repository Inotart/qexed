package qexed.bridge;

import org.bukkit.plugin.Plugin;
import org.bukkit.scheduler.BukkitTask;

/** BukkitTask handle backed by BridgeScheduler task ids. */
public final class BridgeBukkitTask implements BukkitTask {
    private final BridgeScheduler scheduler;
    private final int taskId;
    private final Plugin owner;
    private final boolean sync;

    public BridgeBukkitTask(BridgeScheduler scheduler, int taskId, Plugin owner, boolean sync) {
        this.scheduler = scheduler;
        this.taskId = taskId;
        this.owner = owner;
        this.sync = sync;
    }

    @Override public int getTaskId() { return taskId; }
    @Override public Plugin getOwner() { return owner; }
    @Override public boolean isSync() { return sync; }
    @Override public boolean isCancelled() { return !scheduler.isTaskRunning(taskId); }
    @Override public void cancel() { scheduler.cancelTask(taskId); }
}
