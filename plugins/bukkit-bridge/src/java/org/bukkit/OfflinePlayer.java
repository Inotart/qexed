package org.bukkit;

import java.util.UUID;

/** Minimal Bukkit OfflinePlayer interface for third-party jar loading. */
public interface OfflinePlayer extends ServerOperator {
    boolean isOnline();
    UUID getUniqueId();
    String getName();
    boolean hasPlayedBefore();
}
