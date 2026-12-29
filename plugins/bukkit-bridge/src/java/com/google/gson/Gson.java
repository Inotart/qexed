package com.google.gson;

import java.io.IOException;
import java.io.Reader;
import java.lang.reflect.Array;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import qexed.bridge.Json;

/** Dependency-free Gson subset backed by the bridge JSON parser for third-party jar loading. */
public final class Gson {
    public Gson() {}

    public <T> T fromJson(String json, Class<T> classOfT) {
        return convert(Json.parse(json == null ? "" : json), classOfT);
    }

    public <T> T fromJson(Reader reader, Class<T> classOfT) throws JsonParseException {
        try {
            StringBuilder sb = new StringBuilder();
            char[] buf = new char[4096];
            int read;
            while ((read = reader.read(buf)) >= 0) sb.append(buf, 0, read);
            return fromJson(sb.toString(), classOfT);
        } catch (IOException ex) {
            throw new JsonParseException(ex);
        } catch (IllegalArgumentException ex) {
            throw new JsonParseException(ex);
        }
    }

    public String toJson(Object src) {
        return Json.stringify(src);
    }

    @SuppressWarnings("unchecked")
    private static <T> T convert(Object value, Class<T> type) {
        if (type == String.class) return (T) String.valueOf(value);
        if (type == int.class || type == Integer.class) return (T) Integer.valueOf(Json.asInt(value, 0));
        if (type == long.class || type == Long.class) return (T) Long.valueOf(Json.asLong(value, 0L));
        if (type == double.class || type == Double.class) return (T) Double.valueOf(Json.asDouble(value, 0.0));
        if (type == float.class || type == Float.class) return (T) Float.valueOf((float) Json.asDouble(value, 0.0));
        if (type == boolean.class || type == Boolean.class) return (T) Boolean.valueOf(Json.asBool(value, false));
        if (type == Object.class) return (T) value;
        if (type.isEnum() && type.isEnum()) {
            return (T) Enum.valueOf((Class<? extends Enum>) type, String.valueOf(value));
        }
        if (type.isArray()) {
            List<Object> list = Json.asList(value);
            Class<?> component = type.getComponentType();
            Object array = Array.newInstance(component, list.size());
            for (int i = 0; i < list.size(); i++) Array.set(array, i, convert(list.get(i), component));
            return (T) array;
        }
        if (List.class.isAssignableFrom(type)) {
            List<Object> out = new ArrayList<>();
            for (Object item : Json.asList(value)) out.add(item);
            return (T) out;
        }
        if (Map.class.isAssignableFrom(type)) {
            Map<String, Object> out = new LinkedHashMap<>();
            for (Map.Entry<String, Object> e : Json.asMap(value).entrySet()) out.put(e.getKey(), e.getValue());
            return (T) out;
        }
        return (T) Json.asMap(value);
    }
}
