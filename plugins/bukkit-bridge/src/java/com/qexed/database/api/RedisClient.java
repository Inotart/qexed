package com.qexed.database.api;

import java.util.Map;
import java.util.function.Consumer;

/** Minimal cross-plugin Redis contract. */
public interface RedisClient {
    boolean available();
    String get(String key);
    void set(String key, String value);
    void setex(String key, int seconds, String value);
    long del(String... keys);
    boolean exists(String key);
    long incr(String key);
    void hset(String key, String field, String value);
    String hget(String key, String field);
    Map<String, String> hgetAll(String key);
    long publish(String channel, String message);
    void subscribe(String channel, Consumer<String> listener);
    void unsubscribe(String channel, Consumer<String> listener);
    boolean setIfAbsent(String key, String value, int seconds);
    void setexRaw(String key, String value, int seconds);
    String getRaw(String key);
    void delRaw(String key);
}
