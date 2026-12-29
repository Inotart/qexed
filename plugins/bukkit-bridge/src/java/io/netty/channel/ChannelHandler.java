package io.netty.channel;

/** Netty-free ChannelHandler stub for third-party jars (floodgate) in the isolated JVM bridge. */
public interface ChannelHandler {
    default void handlerAdded(ChannelHandlerContext ctx) throws Exception {}
    default void handlerRemoved(ChannelHandlerContext ctx) throws Exception {}
    default void exceptionCaught(ChannelHandlerContext ctx, Throwable cause) throws Exception {}
}
