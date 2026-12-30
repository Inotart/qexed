package org.bukkit;

import java.util.List;
import java.util.logging.Logger;
import io.papermc.paper.threadedregions.scheduler.GlobalRegionScheduler;
import org.bukkit.plugin.PluginManager;
import org.bukkit.plugin.ServicesManager;
import org.bukkit.plugin.messaging.Messenger;
import org.bukkit.scheduler.BukkitScheduler;

/** Static entry point mirroring the Bukkit facade (bridge-owned implementation). */
public final class Bukkit {
    private static Server server;

    private Bukkit() {}

    public static void setServer(Server instance) { server = instance; }

    public static Server getServer() { return server; }

    public static Logger getLogger() { return server == null ? Logger.getLogger("Bukkit") : server.getLogger(); }

    public static PluginManager getPluginManager() {
        return server == null ? null : server.getPluginManager();
    }

    public static BukkitScheduler getScheduler() {
        return server == null ? null : server.getScheduler();
    }

    public static Messenger getMessenger() {
        return server == null ? null : server.getMessenger();
    }

    public static GlobalRegionScheduler getGlobalRegionScheduler() {
        return server == null ? null : server.getGlobalRegionScheduler();
    }

    public static World getWorld(String name) {
        return server == null ? null : server.getWorld(name);
    }

    public static List<World> getWorlds() {
        return server == null ? java.util.Collections.emptyList() : server.getWorlds();
    }

    public static java.util.Collection<? extends org.bukkit.entity.Player> getOnlinePlayers() {
        return server == null ? java.util.Collections.emptyList() : server.getOnlinePlayers();
    }

    public static ServicesManager getServicesManager() {
        return server == null ? null : server.getServicesManager();
    }

    public static org.bukkit.command.ConsoleCommandSender getConsoleSender() {
        return server == null ? null : server.getConsoleSender();
    }
}
