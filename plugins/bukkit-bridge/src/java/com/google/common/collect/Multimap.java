package com.google.common.collect;

import java.util.Collection;
import java.util.Map;
import java.util.Set;

/** Minimal Guava Multimap contract. */
public interface Multimap<K, V> {
    int size();
    boolean isEmpty();
    boolean containsKey(K key);
    boolean containsValue(V value);
    boolean containsEntry(K key, V value);
    boolean put(K key, V value);
    boolean remove(K key, V value);
    Collection<V> removeAll(K key);
    Collection<V> get(K key);
    Set<K> keySet();
    Collection<V> values();
    Set<Map.Entry<K, V>> entries();
    Map<K, Collection<V>> asMap();
    void clear();
}
