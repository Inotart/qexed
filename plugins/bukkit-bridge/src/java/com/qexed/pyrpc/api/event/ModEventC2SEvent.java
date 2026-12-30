package com.qexed.pyrpc.api.event;

/** Minimal client-to-server mod event envelope. */
public class ModEventC2SEvent {
    private final String mod;
    private final String event;
    private final Object payload;

    public ModEventC2SEvent(String mod, String event, Object payload) {
        this.mod = mod;
        this.event = event;
        this.payload = payload;
    }

    public String getMod() { return mod; }
    public String getEvent() { return event; }
    public Object getPayload() { return payload; }
}
