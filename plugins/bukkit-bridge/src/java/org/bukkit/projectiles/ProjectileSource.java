package org.bukkit.projectiles;

import org.bukkit.entity.Projectile;

/** Minimal ProjectileSource contract. */
public interface ProjectileSource {
    <T extends Projectile> T launchProjectile(Class<? extends T> projectile);
}
