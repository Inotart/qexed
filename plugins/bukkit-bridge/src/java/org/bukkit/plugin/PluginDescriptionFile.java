package org.bukkit.plugin;

import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Parsed `plugin.yml` metadata. */
public final class PluginDescriptionFile {
    private final String name;
    private final String main;
    private final String version;
    private final String apiVersion;
    private final String load;
    private final List<String> depend;
    private final List<String> softdepend;
    private final List<String> loadbefore;
    private final Map<String, Map<String, Object>> commands;
    private final Map<String, Object> permissions;
    private final Map<String, Object> raw;

    public PluginDescriptionFile(Map<String, Object> raw) {
        this.raw = raw == null ? new LinkedHashMap<>() : raw;
        this.name = qexed.bridge.Json.asString(this.raw.get("name"), "");
        this.main = qexed.bridge.Json.asString(this.raw.get("main"), "");
        this.version = qexed.bridge.Json.asString(this.raw.get("version"), "0.0.0");
        this.apiVersion = qexed.bridge.Json.asString(this.raw.get("api-version"), "");
        this.load = qexed.bridge.Json.asString(this.raw.get("load"), "STARTUP");
        this.depend = stringList(this.raw.get("depend"));
        this.softdepend = stringList(this.raw.get("softdepend"));
        this.loadbefore = stringList(this.raw.get("loadbefore"));
        this.commands = new LinkedHashMap<>();
        Object rawCommands = this.raw.get("commands");
        if (rawCommands instanceof Map<?, ?> map) {
            for (Map.Entry<?, ?> entry : map.entrySet()) {
                String key = String.valueOf(entry.getKey());
                if (entry.getValue() instanceof Map<?, ?> cmd) {
                    Map<String, Object> cast = new LinkedHashMap<>();
                    for (Map.Entry<?, ?> field : cmd.entrySet()) {
                        cast.put(String.valueOf(field.getKey()), field.getValue());
                    }
                    commands.put(key, cast);
                } else {
                    commands.put(key, new LinkedHashMap<>());
                }
            }
        }
        this.permissions = new LinkedHashMap<>();
        Object rawPermissions = this.raw.get("permissions");
        if (rawPermissions instanceof Map<?, ?> map) {
            for (Map.Entry<?, ?> entry : map.entrySet()) {
                permissions.put(String.valueOf(entry.getKey()), entry.getValue());
            }
        }
    }

    private static List<String> stringList(Object value) {
        List<String> out = new ArrayList<>();
        if (value instanceof List<?> list) {
            for (Object item : list) {
                if (item != null) out.add(String.valueOf(item));
            }
        } else if (value instanceof String text && !text.isBlank()) {
            out.add(text.trim());
        }
        return Collections.unmodifiableList(out);
    }

    public String getName() { return name; }
    public String getMain() { return main; }
    public String getVersion() { return version; }
    public String getAPIVersion() { return apiVersion; }
    public String getLoad() { return load; }
    public List<String> getDepend() { return depend; }
    public List<String> getSoftDepend() { return softdepend; }
    public List<String> getLoadBefore() { return loadbefore; }
    public Map<String, Map<String, Object>> getCommands() { return Collections.unmodifiableMap(commands); }
    public Map<String, Object> getPermissions() { return Collections.unmodifiableMap(permissions); }
    public Map<String, Object> getRaw() { return Collections.unmodifiableMap(raw); }
}
