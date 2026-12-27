package org.bukkit.plugin;

import java.util.logging.Handler;
import java.util.logging.Level;
import java.util.logging.LogRecord;
import java.util.logging.Logger;

/** Plugin logger: standard java.util.logging writing to bridge stderr. */
public final class PluginLogger extends Logger {
    public PluginLogger(Plugin plugin) {
        super("qexed.bridge.plugin." + plugin.getName(), null);
        setUseParentHandlers(false);
        setLevel(Level.ALL);
        addHandler(new Handler() {
            @Override public void publish(LogRecord record) {
                String message = record.getMessage();
                if (message != null) {
                    System.err.println("[" + plugin.getName() + "/" + record.getLevel().getName() + "] " + message);
                }
                if (record.getThrown() != null) {
                    record.getThrown().printStackTrace(System.err);
                }
            }
            @Override public void flush() { System.err.flush(); }
            @Override public void close() { }
        });
    }
}
