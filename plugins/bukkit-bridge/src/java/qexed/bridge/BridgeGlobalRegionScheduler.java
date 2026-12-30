package qexed.bridge;

import io.papermc.paper.threadedregions.scheduler.GlobalRegionScheduler;
import io.papermc.paper.threadedregions.scheduler.RegionScheduler;
import io.papermc.paper.threadedregions.scheduler.ScheduledTask;
import java.util.function.Consumer;
import org.bukkit.Location;
import org.bukkit.plugin.Plugin;

/** Bridge GlobalRegionScheduler backed by the plugin tick scheduler. */
public final class BridgeGlobalRegionScheduler implements GlobalRegionScheduler {
    private final Bridge bridge;

    public BridgeGlobalRegionScheduler(Bridge bridge) { this.bridge = bridge; }

    @Override public ScheduledTask execute(Plugin plugin, Consumer<ScheduledTask> task) {
        return bridge.scheduler().runTask(plugin, () -> task.accept(null));
    }

    @Override public ScheduledTask runDelayed(Plugin plugin, Consumer<ScheduledTask> task, long delayTicks) {
        return bridge.scheduler().runTaskLater(plugin, () -> task.accept(null), delayTicks);
    }

    @Override public ScheduledTask runAtFixedRate(Plugin plugin, Consumer<ScheduledTask> task, long initialDelayTicks, long periodTicks) {
        return bridge.scheduler().runTaskTimer(plugin, () -> task.accept(null), initialDelayTicks, periodTicks);
    }

    @Override public void runAtFixedRate(Plugin plugin, Consumer<ScheduledTask> task, long initialDelayTicks, long periodTicks, boolean retask) {
        runAtFixedRate(plugin, task, initialDelayTicks, periodTicks);
    }

    @Override public ScheduledTask runAtFixedRate(Plugin plugin, Runnable runnable, long initialDelayTicks, long periodTicks) {
        return bridge.scheduler().runTaskTimer(plugin, runnable, initialDelayTicks, periodTicks);
    }

    @Override public ScheduledTask execute(Runnable runnable) {
        return bridge.scheduler().runTask(null, runnable);
    }

    @Override public ScheduledTask runDelayed(Runnable runnable, long delayTicks) {
        return bridge.scheduler().runTaskLater(null, runnable, delayTicks);
    }

    @Override public ScheduledTask runAtFixedRate(Runnable runnable, long initialDelayTicks, long periodTicks) {
        return bridge.scheduler().runTaskTimer(null, runnable, initialDelayTicks, periodTicks);
    }

    @Override public void cancelTasks(Plugin plugin) {
        bridge.scheduler().cancelTasks(plugin);
    }

    static final class TaskHandle implements ScheduledTask {
        private final BridgeScheduler scheduler;
        private final int id;

        TaskHandle(BridgeScheduler scheduler, int id) { this.scheduler = scheduler; this.id = id; }

        @Override public void cancel() { scheduler.cancelTask(id); }
        @Override public boolean isCancelled() { return !scheduler.isTaskRunning(id); }
        @Override public boolean isRunning() { return scheduler.isTaskRunning(id); }
    }

    /** Single-threaded bridge region scheduler delegating to the global scheduler. */
    public final class BridgeRegionScheduler implements RegionScheduler {
        @Override public ScheduledTask execute(Plugin plugin, Location location, Consumer<ScheduledTask> task) {
            return BridgeGlobalRegionScheduler.this.execute(plugin, task);
        }
        @Override public ScheduledTask runDelayed(Plugin plugin, Location location, Consumer<ScheduledTask> task, long delayTicks) {
            return BridgeGlobalRegionScheduler.this.runDelayed(plugin, task, delayTicks);
        }
        @Override public ScheduledTask runAtFixedRate(Plugin plugin, Location location, Consumer<ScheduledTask> task, long initialDelayTicks, long periodTicks) {
            return BridgeGlobalRegionScheduler.this.runAtFixedRate(plugin, task, initialDelayTicks, periodTicks);
        }
        @Override public void execute(Plugin plugin, int chunkX, int chunkZ, Consumer<ScheduledTask> task) {
            BridgeGlobalRegionScheduler.this.execute(plugin, task);
        }
        @Override public void runDelayed(Plugin plugin, int chunkX, int chunkZ, Consumer<ScheduledTask> task, long delayTicks) {
            BridgeGlobalRegionScheduler.this.runDelayed(plugin, task, delayTicks);
        }
        @Override public boolean isOwnedByCurrentRegion(Plugin plugin, Location location) { return true; }
    }

    public RegionScheduler regionScheduler() { return new BridgeRegionScheduler(); }
}
