package org.bukkit.event;

/** Cancellable event contract. */
public interface Cancellable {
    boolean isCancelled();
    void setCancelled(boolean cancel);
}
