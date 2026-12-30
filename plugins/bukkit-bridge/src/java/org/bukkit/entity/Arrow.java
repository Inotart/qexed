package org.bukkit.entity;

/** Minimal Arrow projectile handle. */
public interface Arrow extends Projectile {
    boolean isCritical();
    void setCritical(boolean critical);
    int getPierceLevel();
    void setPierceLevel(int level);
}
