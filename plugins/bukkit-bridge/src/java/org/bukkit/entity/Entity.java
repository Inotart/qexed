package org.bukkit.entity;

import org.bukkit.command.CommandSender;
import org.bukkit.Location;

/** Minimal Entity handle. */
public interface Entity {
    int getEntityId();
    java.util.UUID getUniqueId();
    String getName();
    Location getLocation();
    boolean isDead();
}
