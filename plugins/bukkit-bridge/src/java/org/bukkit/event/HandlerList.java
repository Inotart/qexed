package org.bukkit.event;

import java.util.Collections;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;

/** Minimal handler registration list (event subclasses own their static list). */
public class HandlerList {
    private final List<Object> registered = new CopyOnWriteArrayList<>();

    public void register(Object listener) { registered.add(listener); }

    public void unregister(Object listener) { registered.remove(listener); }

    public void unregisterAll() { registered.clear(); }

    public List<Object> getRegisteredListeners() {
        return Collections.unmodifiableList(registered);
    }
}
