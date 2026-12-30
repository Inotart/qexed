package com.google.gson;

/** Minimal GsonBuilder subset for third-party jar loading. */
public final class GsonBuilder {
    public GsonBuilder serializeNulls() { return this; }
    public GsonBuilder setPrettyPrinting() { return this; }
    public GsonBuilder disableHtmlEscaping() { return this; }
    public GsonBuilder enableComplexMapKeySerialization() { return this; }
    public GsonBuilder registerTypeAdapter(Object type, Object adapter) { return this; }
    public Gson create() { return new Gson(); }
}
