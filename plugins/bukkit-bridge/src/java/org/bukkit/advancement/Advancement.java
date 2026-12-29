package org.bukkit.advancement;

import org.bukkit.NamespacedKey;

/** Minimal Bukkit Advancement stub for third-party jar loading. */
public final class Advancement {
    private final NamespacedKey key;

    public Advancement(NamespacedKey key) { this.key = key; }

    public NamespacedKey getKey() { return key; }
}
