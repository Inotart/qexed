package com.google.common.collect;

import java.util.Collection;
import java.util.Map;
import java.util.Set;

/** Guava SetMultimap subset for third-party jar loading. */
public interface SetMultimap<K, V> {
    Set<V> get(K key);
    boolean put(K key, V value);
    boolean remove(K key, V value);
    Set<K> keySet();
    Collection<V> values();
    Map<K, Set<V>> asMap();
    boolean containsKey(K key);
    void clear();
}
