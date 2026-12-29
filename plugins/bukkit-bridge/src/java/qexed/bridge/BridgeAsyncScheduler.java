package qexed.bridge;

import io.papermc.paper.threadedregions.scheduler.AsyncScheduler;
import io.papermc.paper.threadedregions.scheduler.ScheduledTask;
import java.util.function.Consumer;
import org.bukkit.plugin.Plugin;

/** Bridge AsyncScheduler backed by the asynchronous bridge task pool. */
public final class BridgeAsyncScheduler implements AsyncScheduler {
    private final Bridge bridge;

    public BridgeAsyncScheduler(Bridge bridge) { this.bridge = bridge; }

    @Override public ScheduledTask runNow(Plugin plugin, Consumer<ScheduledTask> task) {
        return bridge.scheduler().runTaskAsynchronously(plugin, () -> task.accept(null));
    }

    @Override public ScheduledTask runDelayed(Plugin plugin, Consumer<ScheduledTask> task, long delayTicks) {
        return bridge.scheduler().runTaskLaterAsynchronously(plugin, () -> task.accept(null), delayTicks);
    }

    @Override public ScheduledTask runAtFixedRate(Plugin plugin, Consumer<ScheduledTask> task, long initialDelayTicks, long periodTicks) {
        return bridge.scheduler().runTaskTimerAsynchronously(plugin, () -> task.accept(null), initialDelayTicks, periodTicks);
    }
}
