package qexed.bridge;

import java.util.Collection;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.logging.Level;
import java.util.logging.Logger;
import org.bukkit.Bukkit;
import org.bukkit.Location;
import org.bukkit.Server;
import org.bukkit.World;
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

/** Bridge-owned Server facade. */
public final class BridgeServer implements Server {
    private static final class BridgeWorld implements World {
        private final String name;

        BridgeWorld(String name) { this.name = name; }

        @Override public String getName() { return name; }
        @Override public Location getSpawnLocation() { return new Location(this, 0, 64, 0); }
    }

    private final Bridge bridge;
    private final Logger logger = Logger.getLogger("qexed.bridge");
    private final Map<String, BridgeWorld> worlds = new LinkedHashMap<>();

    public BridgeServer(Bridge bridge) {
        this.bridge = bridge;
        worlds.put("minecraft:overworld", new BridgeWorld("minecraft:overworld"));
    }

    @Override public String getName() { return "qexed-bukkit-bridge"; }
    @Override public String getVersion() { return "0.1.0-qexed"; }
    @Override public String getBukkitVersion() { return "qexed-bridge-1.0"; }
    @Override public Logger getLogger() { return logger; }
    @Override public PluginManager getPluginManager() { return bridge.eventBus(); }
    @Override public ServicesManager getServicesManager() { return bridge.services(); }
    @Override public BukkitScheduler getScheduler() { return bridge.scheduler(); }
    @Override public GlobalRegionScheduler getGlobalRegionScheduler() { return bridge.globalRegionScheduler(); }
    @Override public RegionScheduler getRegionScheduler() { return bridge.globalRegionScheduler().regionScheduler(); }
    @Override public AsyncScheduler getAsyncScheduler() { return bridge.asyncScheduler(); }
    @Override public Messenger getMessenger() { return bridge.messenger(); }
    @Override public ConsoleCommandSender getConsoleSender() { return bridge.consoleSender(); }
    @Override public Plugin getPlugin(String name) { return bridge.getPlugin(name); }
    @Override public Plugin[] getPlugins() { return bridge.getPlugins().values().toArray(new Plugin[0]); }
    @Override public Collection<? extends Player> getOnlinePlayers() {
        return Collections.unmodifiableCollection(bridge.getPlayers().values());
    }
    @Override public Player getPlayer(String name) {
        for (Player player : bridge.getPlayers().values()) {
            if (player.getName().equalsIgnoreCase(name)) return player;
        }
        return null;
    }
    @Override public World getWorld(String name) {
        String key = name == null || name.isBlank() ? "minecraft:overworld" : name;
        return worlds.computeIfAbsent(key, BridgeWorld::new);
    }
    @Override public List<World> getWorlds() { return List.copyOf(worlds.values()); }
    @Override public boolean dispatchCommand(CommandSender sender, String commandLine) {
        return bridge.executeCommand(commandLine, sender, true);
    }

    public void unregisterPlugin(Plugin plugin) {
        bridge.getCommands().values().removeIf(command -> command.getPlugin() == plugin);
    }

    public void log(Level level, String message) { logger.log(level, message); }
}
