package org.bukkit.util;

/** Minimal Bukkit 3D vector value object. */
public class Vector {
    public double x;
    public double y;
    public double z;

    public Vector() { this(0.0, 0.0, 0.0); }
    public Vector(double x, double y, double z) { this.x = x; this.y = y; this.z = z; }

    public double getX() { return x; }
    public double getY() { return y; }
    public double getZ() { return z; }
    public Vector setX(double x) { this.x = x; return this; }
    public Vector setY(double y) { this.y = y; return this; }
    public Vector setZ(double z) { this.z = z; return this; }
    public Vector add(Vector other) { return new Vector(x + other.x, y + other.y, z + other.z); }
    public Vector subtract(Vector other) { return new Vector(x - other.x, y - other.y, z - other.z); }
    public Vector multiply(double factor) { return new Vector(x * factor, y * factor, z * factor); }
    public double length() { return Math.sqrt(lengthSquared()); }
    public double lengthSquared() { return x * x + y * y + z * z; }
    public Vector normalize() {
        double len = length();
        return len == 0.0 ? new Vector() : multiply(1.0 / len);
    }
    public Vector clone() { return new Vector(x, y, z); }
}
