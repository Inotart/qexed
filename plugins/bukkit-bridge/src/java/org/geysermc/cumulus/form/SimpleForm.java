package org.geysermc.cumulus.form;

import java.util.List;

/** Minimal Geyser Cumulus simple form. */
public class SimpleForm extends Form {
    private final String content;
    private final List<String> buttons;

    public SimpleForm(String title, String content, List<String> buttons) {
        super(title);
        this.content = content;
        this.buttons = buttons;
    }

    public String getContent() { return content; }
    public List<String> getButtons() { return buttons; }
}
