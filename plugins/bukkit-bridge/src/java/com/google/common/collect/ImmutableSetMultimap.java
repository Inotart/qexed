package com.google.common.collect;

import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.Map;
import java.util.Set;

/** Guava ImmutableSetMultimap subset for third-party jar loading. */
public final class ImmutableSetMultimap<K, V> implements SetMultimap<K, V> {
    private final Map<K, Set<V>> data = new LinkedHashMap<>();

    public static <K, V> ImmutableSetMultimap<K, V> of() { return new ImmutableSetMultimap<>(); }

    public static <K, V> Builder<K, V> builder() { return new Builder<>(); }

    @Override public Set<V> get(K key) {
        return java.util.Collections.unmodifiableSet(data.getOrDefault(key, java.util.Collections.emptySet()));
    }

    @Override public boolean put(K key, V value) {
        return data.computeIfAbsent(key, ignored -> new LinkedHashSet<>()).add(value);
    }

    @Override public boolean remove(K key, V value) {
        Set<V> set = data.get(key);
        return set != null && set.remove(value);
    }

    @Override public Set<K> keySet() { return data.keySet(); }
    @Override public Collection<V> values() {
        Set<V> all = new LinkedHashSet<>();
        data.values().forEach(all::addAll);
        return all;
    }
    @Override public Map<K, Set<V>> asMap() { return data; }
    @Override public boolean containsKey(K key) { return data.containsKey(key); }
    @Override public void clear() { data.clear(); }

    public static final class Builder<K, V> {
        private final ImmutableSetMultimap<K, V> map = new ImmutableSetMultimap<>();
        public Builder<K, V> put(K key, V value) { map.put(key, value); return this; }
        @SafeVarargs
        public final Builder<K, V> putAll(K key, V... values) {
            for (V value : values) map.put(key, value);
            return this;
        }

        public Builder<K, V> putAll(K key, Iterable<? extends V> values) {
            for (V value : values) map.put(key, value);
            return this;
        }
        public Builder<K, V> putAll(SetMultimap<K, V> other) {
            for (K key : other.keySet()) {
                for (V value : other.get(key)) map.put(key, value);
            }
            return this;
        }
        public ImmutableSetMultimap<K, V> build() { return map; }
    }
}
