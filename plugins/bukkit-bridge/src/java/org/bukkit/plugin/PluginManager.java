package org.bukkit.plugin;

import java.util.logging.Logger;
import org.bukkit.event.Event;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;

/** Minimal PluginManager (event registration + plugin lookup + command dispatch). */
public interface PluginManager {
    void registerEvents(Listener listener, Plugin plugin);
    void registerEvent(Class<? extends Event> event, Listener listener, EventPriority priority,
                       EventExecutor executor, Plugin plugin);
    default void registerEvent(Class<? extends Event> event, Listener listener, EventPriority priority,
                               EventExecutor executor, Plugin plugin, boolean ignoreCancelled) {
        registerEvent(event, listener, priority, executor, plugin);
    }
    Plugin getPlugin(String name);
    Plugin[] getPlugins();
    boolean isPluginEnabled(String name);
    boolean isPluginEnabled(Plugin plugin);
    void disablePlugin(Plugin plugin);
    java.util.Set<String> getEventSubscriptions();
    org.bukkit.event.Event callEvent(org.bukkit.event.Event event);
    boolean dispatchCommand(org.bukkit.command.CommandSender sender, String commandLine);
    Logger getLogger();
}
