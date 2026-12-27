package org.bukkit;

import java.util.Collection;
import java.util.logging.Logger;
import org.bukkit.command.CommandSender;
import org.bukkit.command.ConsoleCommandSender;
import org.bukkit.entity.Player;
import org.bukkit.plugin.Plugin;
import org.bukkit.plugin.PluginManager;
import org.bukkit.plugin.messaging.Messenger;
import org.bukkit.scheduler.BukkitScheduler;

/** Minimal Server interface implemented by the JVM bridge. */
public interface Server {
    String getName();
    String getVersion();
    String getBukkitVersion();
    Logger getLogger();
    PluginManager getPluginManager();
    BukkitScheduler getScheduler();
    Messenger getMessenger();
    ConsoleCommandSender getConsoleSender();
    Plugin getPlugin(String name);
    Plugin[] getPlugins();
    Collection<? extends Player> getOnlinePlayers();
    Player getPlayer(String name);
    World getWorld(String name);
    boolean dispatchCommand(CommandSender sender, String commandLine);
}
