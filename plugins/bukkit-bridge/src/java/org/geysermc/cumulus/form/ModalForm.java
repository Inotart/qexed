package org.geysermc.cumulus.form;

/** Minimal Geyser Cumulus modal form. */
public class ModalForm extends Form {
    private final String content;
    private final String button1;
    private final String button2;

    public ModalForm(String title, String content, String button1, String button2) {
        super(title);
        this.content = content;
        this.button1 = button1;
        this.button2 = button2;
    }

    public String getContent() { return content; }
    public String getButton1() { return button1; }
    public String getButton2() { return button2; }
}
