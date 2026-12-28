package org.bukkit.event;

/** Base class for all bridge events. */
public abstract class Event {
    private final HandlerList handlers;

    protected Event() { this(new HandlerList()); }

    protected Event(HandlerList handlers) { this.handlers = handlers; }

    public HandlerList getHandlers() { return handlers; }
}
