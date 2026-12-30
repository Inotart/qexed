package org.bukkit.block.data;

import org.bukkit.Material;

/** Minimal BlockData contract. */
public interface BlockData {
    Material getMaterial();
    boolean matches(BlockData data);
    String getAsString();
    BlockData clone();
}
