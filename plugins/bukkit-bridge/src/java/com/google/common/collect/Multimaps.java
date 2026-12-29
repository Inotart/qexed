package com.google.common.collect;

import java.util.ArrayList;
import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Guava Multimaps subset for third-party jar loading. */
public final class Multimaps {
    private Multimaps() {}

    public static <K, V> Map<K, List<V>> newHashMap() { return new LinkedHashMap<>(); }

    public static <K, V> List<V> get(Map<K, List<V>> map, K key) {
        return map.computeIfAbsent(key, ignored -> new ArrayList<>());
    }

    public static <K, V> boolean put(Map<K, List<V>> map, K key, V value) {
        return get(map, key).add(value);
    }

    public static <K, V> Map<K, Set<V>> newHashSetMap() { return new LinkedHashMap<>(); }
}
