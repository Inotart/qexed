package org.bukkit;

/** Minimal world facade; no NMS or CraftBukkit internals. */
public interface World {
    String getName();
    Location getSpawnLocation();
    default Chunk[] getLoadedChunks() { return new Chunk[0]; }
    default Chunk getChunkAt(int x, int z) { return null; }
    default org.bukkit.block.Block getBlockAt(int x, int y, int z) { return null; }
}
