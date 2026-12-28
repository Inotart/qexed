package org.bukkit.entity;

/** Minimal LivingEntity handle. */
public interface LivingEntity extends Entity {
    double getHealth();
    void setHealth(double health);
    double getMaxHealth();
}
