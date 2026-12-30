package io.papermc.paper.threadedregions.scheduler;

import java.util.function.Consumer;
import org.bukkit.plugin.Plugin;

/** Folia GlobalRegionScheduler contract subset (Paper descriptor compatible). */
public interface GlobalRegionScheduler {
    ScheduledTask execute(Plugin plugin, Consumer<ScheduledTask> task);
    ScheduledTask runDelayed(Plugin plugin, Consumer<ScheduledTask> task, long delayTicks);
    ScheduledTask runAtFixedRate(Plugin plugin, Consumer<ScheduledTask> task, long initialDelayTicks, long periodTicks);
    void runAtFixedRate(Plugin plugin, Consumer<ScheduledTask> task, long initialDelayTicks, long periodTicks, boolean retask);
    ScheduledTask runAtFixedRate(Plugin plugin, Runnable runnable, long initialDelayTicks, long periodTicks);
    ScheduledTask execute(Runnable runnable);
    ScheduledTask runDelayed(Runnable runnable, long delayTicks);
    ScheduledTask runAtFixedRate(Runnable runnable, long initialDelayTicks, long periodTicks);
    void cancelTasks(Plugin plugin);
}
