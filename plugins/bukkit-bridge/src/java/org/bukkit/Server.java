package org.bukkit;

import java.util.Collection;
import java.util.List;
import java.util.logging.Logger;
import org.bukkit.command.CommandSender;
import org.bukkit.command.ConsoleCommandSender;
import org.bukkit.entity.Player;
import org.bukkit.plugin.Plugin;
import org.bukkit.plugin.PluginManager;
import org.bukkit.plugin.ServicesManager;
import org.bukkit.plugin.messaging.Messenger;
import org.bukkit.scheduler.BukkitScheduler;
import io.papermc.paper.threadedregions.scheduler.AsyncScheduler;
import io.papermc.paper.threadedregions.scheduler.GlobalRegionScheduler;
import io.papermc.paper.threadedregions.scheduler.RegionScheduler;

/** Minimal Server interface implemented by the JVM bridge. */
public interface Server {
    String getName();
    String getVersion();
    String getBukkitVersion();
    Logger getLogger();
    PluginManager getPluginManager();
    ServicesManager getServicesManager();
    BukkitScheduler getScheduler();
    GlobalRegionScheduler getGlobalRegionScheduler();
    RegionScheduler getRegionScheduler();
    AsyncScheduler getAsyncScheduler();
    Messenger getMessenger();
    ConsoleCommandSender getConsoleSender();
    Plugin getPlugin(String name);
    Plugin[] getPlugins();
    Collection<? extends Player> getOnlinePlayers();
    Player getPlayer(String name);
    World getWorld(String name);
    List<World> getWorlds();
    boolean dispatchCommand(CommandSender sender, String commandLine);
}
