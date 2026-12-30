package org.bukkit.event.player;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: PlayerFishEvent. */
public class PlayerFishEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private final org.bukkit.entity.Entity caught;
    private final State state;
    public PlayerFishEvent(org.bukkit.entity.Player player, org.bukkit.entity.Entity caught, State state) {
        this.player = player;
        this.caught = caught;
        this.state = state;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public org.bukkit.entity.Entity getCaught() { return caught; }
    public State getState() { return state; }
    public enum State { FISHING, CAUGHT_FISH, CAUGHT_ENTITY, IN_GROUND, FAILED_ATTEMPT, REEL_IN, BITE }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
