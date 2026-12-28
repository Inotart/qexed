package org.bukkit.event.player;

import org.bukkit.entity.Player;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired when a player dies. */
public class PlayerDeathEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Player player;
    private final String cause;
    private String deathMessage;

    public PlayerDeathEvent(Player player, String cause, String deathMessage) {
        this.player = player;
        this.cause = cause == null ? "" : cause;
        this.deathMessage = deathMessage;
    }

    public Player getEntity() { return player; }
    public String getCause() { return cause; }
    public String getDeathMessage() { return deathMessage; }
    public void setDeathMessage(String deathMessage) { this.deathMessage = deathMessage; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
