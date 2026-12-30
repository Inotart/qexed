package com.qexed.database.api;

/** Minimal cross-plugin session lock contract. */
public interface SessionLock {
    boolean available();
    boolean acquire(String server, String uuid, int ttl);
    void takeOver(String server, String uuid, int ttl);
    void renew(String server, String uuid, int ttl);
    void release(String server, String uuid);
    boolean forceRelease(String uuid);
    String owner(String uuid);
}
