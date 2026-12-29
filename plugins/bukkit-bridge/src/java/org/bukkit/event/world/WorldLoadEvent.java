package org.bukkit.event.world;

import org.bukkit.World;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired when a world is loaded. */
public class WorldLoadEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final World world;

    public WorldLoadEvent(World world) { this.world = world; }

    public World getWorld() { return world; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
