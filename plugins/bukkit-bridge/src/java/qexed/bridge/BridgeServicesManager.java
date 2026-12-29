package qexed.bridge;

import java.util.Collection;
import java.util.Collections;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import org.bukkit.plugin.Plugin;
import org.bukkit.plugin.RegisteredServiceProvider;
import org.bukkit.plugin.ServicePriority;
import org.bukkit.plugin.ServicesManager;

/** Bridge implementation of Bukkit ServicesManager. */
public final class BridgeServicesManager implements ServicesManager {
    private final Map<Class<?>, RegisteredServiceProvider<?>> providers = new ConcurrentHashMap<>();

    @Override @SuppressWarnings({"unchecked", "rawtypes"})
    public void register(Class<?> service, Object provider, Plugin plugin, ServicePriority priority) {
        providers.put(service, new RegisteredServiceProvider((Class) service, provider, plugin, priority));
    }

    @Override @SuppressWarnings("unchecked")
    public <T> RegisteredServiceProvider<T> getRegistration(Class<T> service) {
        return (RegisteredServiceProvider<T>) providers.get(service);
    }

    @Override public <T> T load(Class<T> service) {
        RegisteredServiceProvider<T> registration = getRegistration(service);
        return registration == null ? null : registration.getProvider();
    }

    @Override @SuppressWarnings("unchecked")
    public <T> Collection<RegisteredServiceProvider<T>> getRegistrations(Class<T> service) {
        RegisteredServiceProvider<?> registration = providers.get(service);
        return registration == null
                ? Collections.emptyList()
                : Collections.singletonList((RegisteredServiceProvider<T>) registration);
    }

    @Override public Collection<RegisteredServiceProvider<?>> getRegistrations() {
        return Collections.unmodifiableCollection(providers.values());
    }

    @Override public void unregister(Class<?> service, Object provider) {
        RegisteredServiceProvider<?> current = providers.get(service);
        if (current != null && current.getProvider() == provider) providers.remove(service);
    }

    @Override public void unregisterAll(Plugin plugin) {
        providers.entrySet().removeIf(entry -> entry.getValue().getPlugin() == plugin);
    }
}
