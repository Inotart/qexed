package org.bukkit.entity;

/** Minimal ArmorStand handle. */
public interface ArmorStand extends LivingEntity {
    boolean isVisible();
    void setVisible(boolean visible);
    boolean isMarker();
    void setMarker(boolean marker);
    boolean isSmall();
    void setSmall(boolean small);
}
