package org.bukkit.event.player;

import org.bukkit.World;
import org.bukkit.entity.Player;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired when a player switches worlds. */
public class PlayerChangedWorldEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Player player;
    private final World from;

    public PlayerChangedWorldEvent(Player player, World from) {
        this.player = player;
        this.from = from;
    }

    public Player getPlayer() { return player; }
    public World getFrom() { return from; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
