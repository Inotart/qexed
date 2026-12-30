package org.bukkit.configuration;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** In-memory YAML-compatible section, mirroring MemorySection semantics. */
public class MemorySection implements ConfigurationSection {
    protected final Map<String, Object> values = new LinkedHashMap<>();
    private final String currentPath;
    private final ConfigurationSection parent;

    public MemorySection() { this("", null); }

    public MemorySection(String currentPath, ConfigurationSection parent) {
        this.currentPath = currentPath;
        this.parent = parent;
    }

    @Override
    public String getCurrentPath() { return currentPath; }

    @Override
    public Map<String, Object> getValues(boolean deep) {
        return new LinkedHashMap<>(values);
    }

    @Override
    public Set<String> getKeys(boolean deep) {
        Set<String> keys = new LinkedHashSet<>();
        collectKeys("", values, deep, keys);
        return keys;
    }

    private static void collectKeys(String prefix, Map<String, Object> map, boolean deep, Set<String> out) {
        for (Map.Entry<String, Object> entry : map.entrySet()) {
            String path = prefix.isEmpty() ? entry.getKey() : prefix + "." + entry.getKey();
            out.add(path);
            if (deep && entry.getValue() instanceof Map<?, ?> nested) {
                @SuppressWarnings("unchecked")
                Map<String, Object> cast = (Map<String, Object>) nested;
                collectKeys(path, cast, true, out);
            }
        }
    }

    @Override
    public Object get(String path) { return get(path, null); }

    @Override
    public Object get(String path, Object defaultValue) {
        if (path == null || path.isEmpty()) return values;
        String[] parts = path.split("\\.");
        Object current = values;
        for (String part : parts) {
            if (!(current instanceof Map<?, ?> map)) return defaultValue;
            current = map.get(part);
            if (current == null) return defaultValue;
        }
        return current;
    }

    @Override
    public String getString(String path) { return getString(path, null); }

    @Override
    public String getString(String path, String defaultValue) {
        Object value = get(path);
        return value == null ? defaultValue : String.valueOf(value);
    }

    @Override
    public int getInt(String path) { return getInt(path, 0); }

    @Override
    public int getInt(String path, int defaultValue) {
        Object value = get(path);
        if (value instanceof Number number) return number.intValue();
        if (value instanceof String text) {
            try { return Integer.parseInt(text.trim()); } catch (NumberFormatException ignored) { /* fallback */ }
        }
        return defaultValue;
    }

    @Override
    public long getLong(String path) { return getLong(path, 0L); }

    @Override
    public long getLong(String path, long defaultValue) {
        Object value = get(path);
        if (value instanceof Number number) return number.longValue();
        if (value instanceof String text) {
            try { return Long.parseLong(text.trim()); } catch (NumberFormatException ignored) { /* fallback */ }
        }
        return defaultValue;
    }

    @Override
    public boolean getBoolean(String path) { return getBoolean(path, false); }

    @Override
    public boolean getBoolean(String path, boolean defaultValue) {
        Object value = get(path);
        if (value instanceof Boolean bool) return bool;
        if (value instanceof String text) return text.equalsIgnoreCase("true") || text.equals("1");
        if (value instanceof Number number) return number.intValue() != 0;
        return defaultValue;
    }

    @Override
    public double getDouble(String path) { return getDouble(path, 0.0); }

    @Override
    public double getDouble(String path, double defaultValue) {
        Object value = get(path);
        if (value instanceof Number number) return number.doubleValue();
        if (value instanceof String text) {
            try { return Double.parseDouble(text.trim()); } catch (NumberFormatException ignored) { /* fallback */ }
        }
        return defaultValue;
    }

    public List<?> getList(String path, List<?> defaultValue) {
        Object raw = get(path);
        if (raw instanceof List<?> list) return list;
        return defaultValue;
    }

    public List<String> getStringList(String path, List<String> defaultValue) {
        List<?> list = getList(path);
        if (list == null) return defaultValue;
        List<String> result = new ArrayList<>();
        for (Object item : list) result.add(String.valueOf(item));
        return result;
    }

    public List<java.util.Map<?, ?>> getMapList(String path) {
        List<?> list = getList(path);
        if (list == null) return new ArrayList<>();
        List<java.util.Map<?, ?>> result = new ArrayList<>();
        for (Object item : list) {
            if (item instanceof java.util.Map<?, ?> map) result.add(map);
        }
        return result;
    }

    public void addDefault(String path, Object value) {
        if (get(path) == null) set(path, value);
    }

    public List<String> getStringList(String path) {
        List<?> list = getList(path);
        if (list == null) return new ArrayList<>();
        List<String> result = new ArrayList<>(list.size());
        for (Object item : list) {
            if (item != null) result.add(String.valueOf(item));
        }
        return result;
    }

    @Override
    @SuppressWarnings("unchecked")
    public List<?> getList(String path) {
        Object value = get(path);
        if (value instanceof List<?> list) return list;
        return null;
    }

    @Override
    public ConfigurationSection getConfigurationSection(String path) {
        Object value = get(path);
        if (value instanceof ConfigurationSection section) return section;
        if (value instanceof Map<?, ?> map) {
            String fullPath = currentPath.isEmpty() ? path : currentPath + "." + path;
            return new MemorySection(fullPath, this) {{
                @SuppressWarnings("unchecked")
                Map<String, Object> cast = (Map<String, Object>) map;
                values.putAll(cast);
            }};
        }
        return null;
    }

    @Override
    public boolean isConfigurationSection(String path) {
        Object value = get(path);
        return value instanceof ConfigurationSection || value instanceof Map<?, ?>;
    }

    @Override
    @SuppressWarnings("unchecked")
    public void set(String path, Object value) {
        if (path == null || path.isEmpty()) return;
        String[] parts = path.split("\\.");
        Map<String, Object> current = values;
        for (int i = 0; i < parts.length - 1; i++) {
            Object next = current.get(parts[i]);
            if (!(next instanceof Map)) {
                Map<String, Object> nested = new LinkedHashMap<>();
                current.put(parts[i], nested);
                next = nested;
            }
            current = (Map<String, Object>) next;
        }
        if (value == null) current.remove(parts[parts.length - 1]);
        else current.put(parts[parts.length - 1], value);
        if (parent != null && !currentPath.isEmpty()) {
            parent.set(currentPath + "." + path, value);
        }
    }

    @Override
    public boolean contains(String path) { return get(path) != null; }

    /** Direct access to the backing map for load/save implementations. */
    public Map<String, Object> rawValues() { return values; }
}
