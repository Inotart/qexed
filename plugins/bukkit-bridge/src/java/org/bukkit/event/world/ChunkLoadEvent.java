package org.bukkit.event.world;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: ChunkLoadEvent. */
public class ChunkLoadEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.Chunk chunk;
    private final boolean newChunk;
    public ChunkLoadEvent(org.bukkit.Chunk chunk, boolean newChunk) {
        this.chunk = chunk;
        this.newChunk = newChunk;
    }
    public org.bukkit.Chunk getChunk() { return chunk; }
    public boolean isNewChunk() { return newChunk; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
