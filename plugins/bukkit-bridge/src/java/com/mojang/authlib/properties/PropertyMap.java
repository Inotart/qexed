package com.mojang.authlib.properties;

import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.Map;

/** Authlib PropertyMap stub for third-party jar loading in the isolated JVM bridge. */
public final class PropertyMap {
    private final Map<String, Property> properties = new LinkedHashMap<>();

    public void put(String name, Property property) { properties.put(name, property); }
    public Property get(String name) { return properties.get(name); }
    public Collection<Property> values() { return properties.values(); }
    public Map<String, Property> entries() { return new LinkedHashMap<>(properties); }
    public boolean containsKey(String name) { return properties.containsKey(name); }
    public int size() { return properties.size(); }
}
