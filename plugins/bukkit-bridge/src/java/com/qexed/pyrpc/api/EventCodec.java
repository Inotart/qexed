package com.qexed.pyrpc.api;

import java.util.List;

/** Cross-plugin RPC event codec base class (bridge-owned signature subset). */
public abstract class EventCodec<T> implements PyrpcCodec<T> {
    private final String mod;
    private final String system;
    private final String event;

    protected EventCodec(String mod, String system, String event) {
        this.mod = mod == null ? "" : mod;
        this.system = system == null ? "" : system;
        this.event = event == null ? "" : event;
    }

    public String getMod() { return mod; }
    public String getSystem() { return system; }
    public String getEvent() { return event; }
    public String getFullKey() { return mod + ":" + system + ":" + event; }

    @Override public final T decode(List<Object> input) throws Exception {
        return decodePayload(input == null || input.isEmpty() ? null : input.get(0));
    }

    @Override public final List<Object> encode(T value) throws Exception {
        return java.util.Collections.singletonList(encodePayload(value));
    }

    protected abstract Object encodePayload(T value) throws Exception;
    protected abstract T decodePayload(Object payload) throws Exception;
}
