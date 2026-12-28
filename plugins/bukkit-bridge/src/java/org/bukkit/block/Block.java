package org.bukkit.block;

import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.World;

/** Minimal Block handle (read-only position/type in MVP). */
public class Block {
    private final World world;
    private final int x;
    private final int y;
    private final int z;
    private Material type;

    public Block(World world, int x, int y, int z, Material type) {
        this.world = world;
        this.x = x;
        this.y = y;
        this.z = z;
        this.type = type == null ? Material.UNKNOWN : type;
    }

    public World getWorld() { return world; }
    public int getX() { return x; }
    public int getY() { return y; }
    public int getZ() { return z; }
    public Location getLocation() { return new Location(world, x, y, z); }
    public Material getType() { return type; }
    public void setType(Material type) { this.type = type == null ? Material.AIR : type; }
}
