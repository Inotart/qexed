package io.papermc.paper.event.packet;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: PlayerChunkLoadEvent. */
public class PlayerChunkLoadEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private final org.bukkit.Chunk chunk;
    public PlayerChunkLoadEvent(org.bukkit.entity.Player player, org.bukkit.Chunk chunk) {
        this.player = player;
        this.chunk = chunk;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public org.bukkit.Chunk getChunk() { return chunk; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
