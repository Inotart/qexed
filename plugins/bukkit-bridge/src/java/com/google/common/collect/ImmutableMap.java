package com.google.common.collect;

import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.Map;

/** Guava ImmutableMap subset for third-party jar loading. */
public final class ImmutableMap<K, V> extends LinkedHashMap<K, V> {
    public static <K, V> ImmutableMap<K, V> of() { return new ImmutableMap<>(); }

    public static <K, V> ImmutableMap<K, V> of(K k1, V v1) {
        ImmutableMap<K, V> out = new ImmutableMap<>();
        out.put(k1, v1);
        return out;
    }

    public static <K, V> ImmutableMap<K, V> of(K k1, V v1, K k2, V v2) {
        ImmutableMap<K, V> out = of(k1, v1);
        out.put(k2, v2);
        return out;
    }

    public static <K, V> Builder<K, V> builder() { return new Builder<>(); }

    public static final class Builder<K, V> {
        private final ImmutableMap<K, V> map = new ImmutableMap<>();
        public Builder<K, V> put(K key, V value) { map.put(key, value); return this; }
        public Builder<K, V> putAll(Map<? extends K, ? extends V> other) { map.putAll(other); return this; }
        public ImmutableMap<K, V> build() { return map; }
    }
}
