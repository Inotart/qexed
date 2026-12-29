package org.bukkit.event.server;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;
import org.bukkit.plugin.Plugin;

/** Fired when a plugin is disabled. */
public class PluginDisableEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Plugin plugin;

    public PluginDisableEvent(Plugin plugin) { this.plugin = plugin; }

    public Plugin getPlugin() { return plugin; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
