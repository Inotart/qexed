package org.bukkit.configuration;

import java.util.List;
import java.util.Map;
import java.util.Set;

/** Minimal configuration section with dot-path access. */
public interface ConfigurationSection {
    Map<String, Object> getValues(boolean deep);
    Set<String> getKeys(boolean deep);
    String getCurrentPath();
    Object get(String path);
    Object get(String path, Object defaultValue);
    String getString(String path);
    String getString(String path, String defaultValue);
    int getInt(String path);
    int getInt(String path, int defaultValue);
    long getLong(String path);
    long getLong(String path, long defaultValue);
    boolean getBoolean(String path);
    boolean getBoolean(String path, boolean defaultValue);
    double getDouble(String path);
    double getDouble(String path, double defaultValue);
    List<String> getStringList(String path);
    List<String> getStringList(String path, List<String> defaultValue);
    List<?> getList(String path);
    List<?> getList(String path, List<?> defaultValue);
    List<Map<?, ?>> getMapList(String path);
    void addDefault(String path, Object value);
    ConfigurationSection getConfigurationSection(String path);
    boolean isConfigurationSection(String path);
    void set(String path, Object value);
    boolean contains(String path);
}
