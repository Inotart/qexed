package org.geysermc.cumulus.form;

import java.util.List;

/** Minimal Geyser Cumulus custom form. */
public class CustomForm extends Form {
    private final List<Object> components;

    public CustomForm(String title, List<Object> components) {
        super(title);
        this.components = components;
    }

    public List<Object> getComponents() { return components; }
}
