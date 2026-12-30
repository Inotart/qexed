package org.geysermc.cumulus.form;

/** Minimal Geyser Cumulus form base (bridge-owned signature subset). */
public abstract class Form {
    private final String title;

    protected Form(String title) { this.title = title; }
    public String getTitle() { return title; }
}
