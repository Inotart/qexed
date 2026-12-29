package io.netty.channel;

/** Netty-free Channel stub for third-party jar loading. */
public interface Channel {
    boolean isActive();
    String id();
}
