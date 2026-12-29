package io.netty.util;

/** Netty-free AttributeKey stub for third-party plugins (floodgate) loading in the isolated JVM bridge. */
public final class AttributeKey<T> {
    private final String name;

    private AttributeKey(String name) { this.name = name; }

    public static <T> AttributeKey<T> valueOf(String name) {
        if (name == null || name.isBlank()) throw new IllegalArgumentException("empty attribute name");
        return new AttributeKey<>(name);
    }

    public String name() { return name; }

    @Override public String toString() { return name; }
}
