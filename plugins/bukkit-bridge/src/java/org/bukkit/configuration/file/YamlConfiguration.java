package org.bukkit.configuration.file;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;

/** Minimal YamlConfiguration implementation (no SnakeYAML dependency). */
public class YamlConfiguration extends FileConfiguration {

    /** Paper-compatible YamlConfiguration.isSet(String). */
    public boolean isSet(String path) { return contains(path); }

    /** Paper-compatible YamlConfiguration.options(). */
    public YamlConfigurationOptions options() { return new YamlConfigurationOptions(this); }

    /** Paper-compatible YamlConfiguration.addDefault(String, Object). */
    public void addDefault(String path, Object value) {
        if (path != null && !contains(path)) set(path, value);
    }

    public static YamlConfiguration loadConfiguration(File file) throws IOException {
        YamlConfiguration config = new YamlConfiguration();
        if (file.isFile()) {
            config.loadFromString(java.nio.file.Files.readString(file.toPath(), StandardCharsets.UTF_8));
        }
        return config;
    }

    public static YamlConfiguration loadConfiguration(InputStream in) throws IOException {
        YamlConfiguration config = new YamlConfiguration();
        config.loadFromString(new String(in.readAllBytes(), StandardCharsets.UTF_8));
        return config;
    }

    public static YamlConfiguration loadConfiguration(java.nio.file.Path path) throws IOException {
        return loadConfiguration(path.toFile());
    }

    /** Bridge helper: load `<dataFolder>/config.yml` if present. */
    public static YamlConfiguration createFor(java.io.File dataFolder) {
        YamlConfiguration config = new YamlConfiguration();
        config.reloadFromFile(dataFolder);
        return config;
    }

    /** Bridge helper: reload `<dataFolder>/config.yml` in place. */
    public void reloadFromFile(java.io.File dataFolder) {
        try {
            loadFrom(new java.io.File(dataFolder, "config.yml"));
        } catch (IOException ex) {
            java.util.logging.Logger.getLogger("qexed.bridge.config")
                    .warning("reloadConfig failed: " + ex);
        }
    }

    /** Bridge helper: create `<dataFolder>/config.yml` if absent. */
    public void saveDefault(java.io.File dataFolder) {
        java.io.File file = new java.io.File(dataFolder, "config.yml");
        if (!file.isFile()) {
            try {
                save(file);
            } catch (IOException ex) {
                java.util.logging.Logger.getLogger("qexed.bridge.config")
                        .warning("saveDefaultConfig failed: " + ex);
            }
        }
    }
}
