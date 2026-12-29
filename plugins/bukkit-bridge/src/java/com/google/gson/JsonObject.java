package com.google.gson;

import java.util.LinkedHashMap;
import java.util.Map;
import qexed.bridge.Json;

/** Minimal Gson JsonObject stub backed by bridge JSON parser. */
public final class JsonObject extends JsonElement {
    private final Map<String, Object> members = new LinkedHashMap<>();

    public JsonObject add(String property, String value) { members.put(property, value); return this; }
    public JsonObject addProperty(String property, String value) { return add(property, value); }
    public JsonObject addProperty(String property, Number value) { members.put(property, value); return this; }
    public JsonObject addProperty(String property, Boolean value) { members.put(property, value); return this; }
    public JsonObject add(String property, JsonElement value) { members.put(property, value == null ? null : value.unwrap()); return this; }

    public String get(String property) {
        Object value = members.get(property);
        return value == null ? null : String.valueOf(value);
    }

    public boolean has(String property) { return members.containsKey(property); }

    @Override public Object unwrap() { return new LinkedHashMap<>(members); }
    public static JsonObject parse(String text) {
        JsonObject out = new JsonObject();
        for (Map.Entry<String, Object> entry : Json.asMap(Json.parse(text)).entrySet()) {
            out.members.put(entry.getKey(), entry.getValue());
        }
        return out;
    }
}
