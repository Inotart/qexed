package org.bukkit.configuration.file;

/** Minimal Bukkit YamlConfigurationOptions stub. */
public final class YamlConfigurationOptions {
    private final FileConfiguration configuration;

    public YamlConfigurationOptions(FileConfiguration configuration) {
        this.configuration = configuration;
    }

    public FileConfiguration configuration() { return configuration; }
    public YamlConfigurationOptions header(String header) { return this; }
    public String header() { return ""; }
    public YamlConfigurationOptions copyDefaults(boolean value) { return this; }
    public boolean copyDefaults() { return false; }
    public YamlConfigurationOptions pathSeparator(char value) { return this; }
    public char pathSeparator() { return '.'; }
}
