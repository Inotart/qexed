package com.google.gson;

/** Gson parse exception subset. */
public class JsonParseException extends RuntimeException {
    public JsonParseException(String message) { super(message); }
    public JsonParseException(Throwable cause) { super(cause); }
}
