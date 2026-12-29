package org.bukkit.event.player;

import org.bukkit.Location;
import org.bukkit.entity.Player;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired when a player respawns. */
public class PlayerRespawnEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Player player;
    private Location respawnLocation;
    private final boolean isBedSpawn;

    public PlayerRespawnEvent(Player player, Location respawnLocation, boolean isBedSpawn) {
        this.player = player;
        this.respawnLocation = respawnLocation;
        this.isBedSpawn = isBedSpawn;
    }

    public Player getPlayer() { return player; }
    public Location getRespawnLocation() { return respawnLocation; }
    public void setRespawnLocation(Location location) { this.respawnLocation = location; }
    public boolean isBedSpawn() { return isBedSpawn; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
