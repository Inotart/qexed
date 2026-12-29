package com.google.gson.reflect;

/** Minimal Gson TypeToken stub for generic type capture. */
public class TypeToken<T> {
    protected TypeToken() {}

    public java.lang.reflect.Type getType() { return Object.class; }

    public Class<? super T> getRawType() { return (Class<? super T>) Object.class; }
}
