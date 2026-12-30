package org.bukkit;

import org.bukkit.block.Block;
import org.bukkit.entity.Entity;

/** Minimal Chunk handle. */
public interface Chunk {
    int getX();
    int getZ();
    World getWorld();
    Block getBlock(int x, int y, int z);
    Block getBlockAt(int x, int y, int z);
    boolean isLoaded();
    boolean load(boolean generate);
    boolean unload(boolean save, boolean unload);
    Entity[] getEntities();
}
