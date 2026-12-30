package com.google.common.collect;

import java.util.Collection;
import java.util.HashMap;
import java.util.Map;
import java.util.Set;

/** Minimal Guava HashMultimap subset. */
public final class HashMultimap<K, V> {
    private final Map<K, Set<V>> map = new HashMap<>();

    public static <K, V> HashMultimap<K, V> create() { return new HashMultimap<>(); }

    public boolean put(K key, V value) {
        return map.computeIfAbsent(key, k -> new java.util.LinkedHashSet<>()).add(value);
    }
    public Set<V> get(K key) { return map.getOrDefault(key, java.util.Collections.emptySet()); }
    public Collection<V> removeAll(K key) { return map.remove(key); }
    public boolean containsKey(K key) { return map.containsKey(key); }
    public Set<K> keySet() { return map.keySet(); }
    public boolean isEmpty() { return map.isEmpty(); }
    public void clear() { map.clear(); }
}
