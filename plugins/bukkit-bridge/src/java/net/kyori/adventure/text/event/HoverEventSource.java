package net.kyori.adventure.text.event;

/** Minimal Adventure HoverEventSource contract. */
public interface HoverEventSource<T> {
    static HoverEventSource<?> unbox(HoverEventSource<?> source) { return source; }
}
