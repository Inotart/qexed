package org.bukkit;

import java.util.Locale;
import java.util.Objects;
import org.bukkit.plugin.Plugin;

/** Minimal namespaced key. */
public final class NamespacedKey {
    private final String namespace;
    private final String key;

    public NamespacedKey(String namespace, String key) {
        this.namespace = Objects.requireNonNull(namespace, "namespace").toLowerCase(Locale.ROOT);
        this.key = Objects.requireNonNull(key, "key").toLowerCase(Locale.ROOT);
        if (this.namespace.isEmpty() || this.key.isEmpty()) {
            throw new IllegalArgumentException("namespace and key must be non-empty");
        }
    }

    /** Paper-compatible (Plugin, String) constructor. */
    public NamespacedKey(Plugin plugin, String key) {
        this(plugin == null ? "minecraft" : plugin.getName().toLowerCase(Locale.ROOT), key);
    }

    public static NamespacedKey minecraft(String key) {
        return new NamespacedKey("minecraft", key);
    }

    public static NamespacedKey fromString(String string) {
        if (string == null) return null;
        int idx = string.indexOf(':');
        if (idx <= 0 || idx >= string.length() - 1) return null;
        String namespace = string.substring(0, idx).toLowerCase(java.util.Locale.ROOT);
        String key = string.substring(idx + 1);
        if (!namespace.matches("[a-z0-9_.-]+") || !key.matches("[a-z0-9_./-]+")) return null;
        return new NamespacedKey(namespace, key);
    }

    public String getNamespace() { return namespace; }
    public String getKey() { return key; }

    @Override
    public String toString() { return namespace + ":" + key; }

    @Override
    public boolean equals(Object other) {
        if (!(other instanceof NamespacedKey that)) return false;
        return namespace.equals(that.namespace) && key.equals(that.key);
    }

    @Override
    public int hashCode() { return Objects.hash(namespace, key); }
}
