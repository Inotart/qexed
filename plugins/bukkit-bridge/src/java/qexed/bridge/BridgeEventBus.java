package qexed.bridge;

import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.logging.Level;
import java.util.logging.Logger;
import org.bukkit.command.CommandSender;
import org.bukkit.event.Cancellable;
import org.bukkit.event.Event;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.plugin.Plugin;
import org.bukkit.plugin.PluginManager;

/** Event bus with @EventHandler reflection, priority ordering and interest reporting. */
public final class BridgeEventBus implements PluginManager {
    private record Registration(Plugin plugin, Listener listener, Method method,
                                Class<? extends Event> eventClass, EventPriority priority,
                                boolean ignoreCancelled, int order,
                                org.bukkit.plugin.EventExecutor executor) {}

    private final Bridge bridge;
    private final List<Registration> registrations = new CopyOnWriteArrayList<>();
    private final Logger logger = Logger.getLogger("qexed.bridge.events");
    private int nextOrder;

    public BridgeEventBus(Bridge bridge) { this.bridge = bridge; }

    @Override
    public void registerEvents(Listener listener, Plugin plugin) {
        for (Method method : listener.getClass().getDeclaredMethods()) {
            EventHandler annotation = method.getAnnotation(EventHandler.class);
            if (annotation == null) continue;
            Class<?>[] params = method.getParameterTypes();
            if (params.length != 1 || !Event.class.isAssignableFrom(params[0])) {
                logger.warning("Ignoring invalid @EventHandler " + method.getName() + " on " + plugin.getName());
                continue;
            }
            @SuppressWarnings("unchecked")
            Class<? extends Event> eventClass = (Class<? extends Event>) params[0];
            method.setAccessible(true);
            registrations.add(new Registration(plugin, listener, method, eventClass,
                    annotation.priority(), annotation.ignoreCancelled(), nextOrder++, null));
        }
    }

    @Override
    public void registerEvent(Class<? extends Event> eventClass, Listener listener,
                              EventPriority priority, org.bukkit.plugin.EventExecutor executor,
                              Plugin plugin) {
        if (eventClass == null || listener == null || executor == null) return;
        registrations.add(new Registration(plugin, listener, null, eventClass,
                priority == null ? EventPriority.NORMAL : priority, false, nextOrder++, executor));
    }

    public boolean hasListeners(Class<? extends Event> eventClass) {
        for (Registration registration : registrations) {
            if (registration.eventClass().isAssignableFrom(eventClass)) return true;
        }
        return false;
    }

    @Override
    public Event callEvent(Event event) {
        List<Registration> matching = new ArrayList<>();
        for (Registration registration : registrations) {
            if (registration.eventClass().isInstance(event)) matching.add(registration);
        }
        matching.sort(Comparator.comparingInt((Registration r) -> r.priority().ordinal())
                .thenComparingInt(Registration::order));
        for (Registration registration : matching) {
            if (registration.ignoreCancelled() && event instanceof Cancellable cancellable
                    && cancellable.isCancelled()) {
                continue;
            }
            try {
                if (registration.executor() != null) {
                    registration.executor().execute(registration.listener(), event);
                } else {
                    registration.method().invoke(registration.listener(), event);
                }
                bridge.recordCallback();
            } catch (IllegalAccessException | InvocationTargetException
                    | org.bukkit.plugin.EventException ex) {
                Throwable cause = ex instanceof InvocationTargetException invocation
                        ? invocation.getTargetException() : ex;
                logger.log(Level.WARNING, "EventHandler failed in plugin " + registration.plugin().getName()
                        + (registration.method() == null ? "" : ": " + registration.method().getName()), cause);
            }
        }
        return event;
    }

    @Override
    public Set<String> getEventSubscriptions() {
        Set<String> names = new LinkedHashSet<>();
        for (Registration registration : registrations) {
            names.add(registration.eventClass().getSimpleName());
        }
        return Collections.unmodifiableSet(names);
    }

    @Override public Plugin getPlugin(String name) { return bridge.getPlugin(name); }
    @Override public Plugin[] getPlugins() { return bridge.getPlugins().values().toArray(new Plugin[0]); }
    @Override public boolean isPluginEnabled(String name) {
        Plugin plugin = bridge.getPlugin(name);
        return plugin != null && plugin.isEnabled();
    }
    @Override public boolean isPluginEnabled(Plugin plugin) {
        return plugin != null && plugin.isEnabled() && bridge.getPlugin(plugin.getName()) == plugin;
    }
    @Override public void disablePlugin(Plugin plugin) {
        if (plugin == null) return;
        try { plugin.onDisable(); } catch (Throwable ex) {
            logger.log(Level.WARNING, "onDisable failed for " + plugin.getName(), ex);
        }
        if (plugin instanceof org.bukkit.plugin.java.JavaPlugin javaPlugin) {
            javaPlugin.setEnabled(false);
        }
        registrations.removeIf(registration -> registration.plugin() == plugin);
        bridge.server().unregisterPlugin(plugin);
    }
    @Override public boolean dispatchCommand(CommandSender sender, String commandLine) {
        return bridge.executeCommand(commandLine, sender, true);
    }
    @Override public Logger getLogger() { return logger; }
}
