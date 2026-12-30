package org.bukkit.plugin;

import org.bukkit.event.Event;
import org.bukkit.event.Listener;

/** Executes a registered Bukkit event listener. */
@FunctionalInterface
public interface EventExecutor {
    void execute(Listener listener, Event event) throws EventException;
}
