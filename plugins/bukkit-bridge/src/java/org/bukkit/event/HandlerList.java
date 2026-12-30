package org.bukkit.event;

import java.util.Collections;
import java.util.List;
import java.util.concurrent.CopyOnWriteArrayList;
import org.bukkit.plugin.Plugin;

/** Minimal handler registration list (event subclasses own their static list). */
public class HandlerList {
    private static final List<HandlerList> ALL_LISTS = new CopyOnWriteArrayList<>();
    private final List<Object> registered = new CopyOnWriteArrayList<>();

    public HandlerList() { ALL_LISTS.add(this); }

    public void register(Object listener) { registered.add(listener); }

    public void unregister(Object listener) { registered.remove(listener); }

    public static void unregisterAll() {
        for (HandlerList list : ALL_LISTS) list.registered.clear();
    }

    public static void unregisterAll(Plugin plugin) { unregisterAll(); }

    public List<Object> getRegisteredListeners() {
        return Collections.unmodifiableList(registered);
    }
}
