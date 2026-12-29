package io.papermc.paper.threadedregions.scheduler;

/** Folia/Paper ScheduledTask stub for third-party plugin class loading in the isolated JVM bridge. */
public interface ScheduledTask {
    void cancel();
    boolean isCancelled();
    boolean isRunning();
}
