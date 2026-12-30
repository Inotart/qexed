package org.bukkit.plugin.java;

import java.io.File;
import java.util.Collections;
import java.util.List;
import java.util.logging.Logger;
import org.bukkit.Bukkit;
import org.bukkit.Server;
import org.bukkit.command.Command;
import org.bukkit.command.CommandExecutor;
import org.bukkit.command.CommandSender;
import org.bukkit.command.PluginCommand;
import org.bukkit.command.TabCompleter;
import org.bukkit.configuration.file.FileConfiguration;
import org.bukkit.configuration.file.YamlConfiguration;
import org.bukkit.plugin.Plugin;
import org.bukkit.plugin.PluginDescriptionFile;
import org.bukkit.plugin.PluginLogger;
import org.bukkit.plugin.PluginManager;
import org.bukkit.plugin.messaging.Messenger;
import org.bukkit.scheduler.BukkitScheduler;
import qexed.bridge.Bridge;
import qexed.bridge.PluginClassLoader;

/** Base class for Bukkit plugins (lifecycle, config, data folder, logger). */
public abstract class JavaPlugin implements Plugin, CommandExecutor, TabCompleter {
    private Bridge bridge;
    private PluginDescriptionFile description;
    private PluginClassLoader pluginClassLoader;
    private File dataFolder;
    private YamlConfiguration config;
    private PluginLogger logger;
    private boolean enabled;

    /** Called by PluginLoader before onEnable; not part of the public Bukkit API. */
    public final void initialize(Bridge bridge, PluginDescriptionFile description,
                                 PluginClassLoader loader, File dataFolder) {
        this.bridge = bridge;
        this.description = description;
        this.pluginClassLoader = loader;
        this.dataFolder = dataFolder;
        this.logger = new PluginLogger(this);
        this.config = YamlConfiguration.createFor(dataFolder);
    }

    public final Bridge bridge() { return bridge; }
    public final PluginClassLoader getClassLoader() { return pluginClassLoader; }

    @Override public void onLoad() {}
    @Override public void onEnable() {}
    @Override public void onDisable() {}

    @Override public boolean onCommand(CommandSender sender, Command command, String label, String[] args) {
        return false;
    }

    @Override public List<String> onTabComplete(CommandSender sender, Command command, String alias, String[] args) {
        return Collections.emptyList();
    }

    public void saveDefaultConfig() {
        if (config == null) return;
        config.saveDefault(dataFolder);
    }

    public void reloadConfig() {
        if (config == null) return;
        config.reloadFromFile(dataFolder);
    }

    public void saveConfig() {
        if (config == null) return;
        try {
            config.save(new File(dataFolder, "config.yml"));
        } catch (java.io.IOException ex) {
            getLogger().warning("saveConfig failed: " + ex);
        }
    }

    @Override public PluginDescriptionFile getDescription() { return description; }
    @Override public File getDataFolder() { return dataFolder; }
    @Override public PluginLogger getLogger() { return logger; }
    @Override public boolean isEnabled() { return enabled; }
    public final void setEnabled(boolean enabled) { this.enabled = enabled; }
    @Override public Server getServer() { return Bukkit.getServer(); }
    @Override public String getName() { return description == null ? getClass().getSimpleName() : description.getName(); }
    /** Paper-compatible descriptor: PluginCommand. */
    public PluginCommand getCommand(String name) {
        if (bridge == null || name == null) return null;
        qexed.bridge.BridgeCommand command = bridge.getCommands().get(name);
        return command != null && command.getPlugin() == this ? command : null;
    }

    public PluginManager getPluginManager() { return Bukkit.getPluginManager(); }
    public BukkitScheduler getScheduler() { return Bukkit.getScheduler(); }
    public Messenger getMessenger() { return Bukkit.getMessenger(); }
    /** Paper-compatible descriptor: FileConfiguration (covariant override not used). */
    public FileConfiguration getConfig() { return config; }

    /** Copy a bundled plugin resource into the data folder. */
    public void saveResource(String resourcePath, boolean replace) {
        if (resourcePath == null || resourcePath.isEmpty()) return;
        java.io.File out = new java.io.File(dataFolder, resourcePath);
        if (out.exists() && !replace) return;
        try (java.io.InputStream in = getClass().getClassLoader().getResourceAsStream(resourcePath)) {
            if (in == null) return;
            java.io.File parent = out.getParentFile();
            if (parent != null) parent.mkdirs();
            java.nio.file.Files.copy(in, out.toPath(), java.nio.file.StandardCopyOption.REPLACE_EXISTING);
        } catch (java.io.IOException ex) {
            getLogger().warning("saveResource failed: " + ex);
        }
    }
}
