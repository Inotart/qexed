package com.google.common.cache;

import java.util.LinkedHashMap;
import java.util.Map;
import java.util.concurrent.TimeUnit;

/** Minimal Guava CacheBuilder subset. */
public final class CacheBuilder {
    private CacheBuilder() {}

    public static CacheBuilder newBuilder() { return new CacheBuilder(); }
    public CacheBuilder maximumSize(long size) { return this; }
    public CacheBuilder expireAfterWrite(long duration, TimeUnit unit) { return this; }
    public CacheBuilder expireAfterAccess(long duration, TimeUnit unit) { return this; }
    public <K, V> Cache<K, V> build() { return new Cache<>(); }

    public static final class Cache<K, V> {
        private final Map<K, V> map = new LinkedHashMap<>();

        public V getIfPresent(K key) { return map.get(key); }
        public void put(K key, V value) { map.put(key, value); }
        public void invalidate(K key) { map.remove(key); }
        public void invalidateAll() { map.clear(); }
        public long size() { return map.size(); }
    }
}
