package org.bukkit.block;

import org.bukkit.Location;
import org.bukkit.Material;

/** Minimal BlockState handle. */
public interface BlockState {
    Block getBlock();
    Material getType();
    Location getLocation();
    boolean update();
}
