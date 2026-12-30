package org.bukkit.entity;

/** Minimal Projectile handle. */
public interface Projectile extends Entity {
    Entity getShooter();
    void setShooter(Entity shooter);
    boolean doesBounce();
    void setBounce(boolean bounce);
    float getGravity();
    void setGravity(float gravity);
    double getSpeed();
    void setVelocity(org.bukkit.util.Vector velocity);
}
