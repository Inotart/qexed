package io.netty.channel;

/** Netty-free ChannelFuture stub for third-party jar loading. */
public interface ChannelFuture {
    boolean isDone();
    boolean isSuccess();
    Throwable cause();
    Channel channel();
}
