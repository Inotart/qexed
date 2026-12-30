package org.bukkit.block;

/** Minimal Bukkit BlockFace enum subset. */
public enum BlockFace {
    NORTH(0, 0, -1), SOUTH(0, 0, 1), EAST(1, 0, 0), WEST(-1, 0, 0),
    UP(0, 1, 0), DOWN(0, -1, 0),
    NORTH_EAST(1, 0, -1), NORTH_WEST(-1, 0, -1),
    SOUTH_EAST(1, 0, 1), SOUTH_WEST(-1, 0, 1);

    private final int modX, modY, modZ;

    BlockFace(int modX, int modY, int modZ) {
        this.modX = modX; this.modY = modY; this.modZ = modZ;
    }

    public int getModX() { return modX; }
    public int getModY() { return modY; }
    public int getModZ() { return modZ; }
}
