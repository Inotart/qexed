package org.bukkit.event.player;

import org.bukkit.entity.Player;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Fired when a player completes an advancement. */
public class PlayerAdvancementDoneEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Player player;
    private final Object advancement;

    public PlayerAdvancementDoneEvent(Player player, Object advancement) {
        this.player = player;
        this.advancement = advancement;
    }

    public Player getPlayer() { return player; }
    public Object getAdvancement() { return advancement; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
