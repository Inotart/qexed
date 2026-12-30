package org.geysermc.cumulus.response;

/** Minimal Geyser Cumulus simple form response. */
public class SimpleFormResponse {
    private final int clickedButtonId;

    public SimpleFormResponse(int clickedButtonId) { this.clickedButtonId = clickedButtonId; }
    public int getClickedButtonId() { return clickedButtonId; }
    public boolean isClosed() { return clickedButtonId < 0; }
}
