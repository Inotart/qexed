package org.bukkit.plugin;

import java.util.Collection;

/** Bukkit ServicesManager contract (interface, matching Paper's descriptor). */
public interface ServicesManager {
    void register(Class<?> service, Object provider, Plugin plugin, ServicePriority priority);
    <T> RegisteredServiceProvider<T> getRegistration(Class<T> service);
    <T> T load(Class<T> service);
    <T> Collection<RegisteredServiceProvider<T>> getRegistrations(Class<T> service);
    Collection<RegisteredServiceProvider<?>> getRegistrations();
    void unregister(Class<?> service, Object provider);
    void unregisterAll(Plugin plugin);
}
