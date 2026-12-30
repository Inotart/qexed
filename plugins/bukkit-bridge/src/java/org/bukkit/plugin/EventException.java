package org.bukkit.plugin;

/** Thrown when a Bukkit event executor fails. */
public class EventException extends Exception {
    public EventException(Throwable cause) {
        super(cause);
    }

    public EventException(String message) {
        super(message);
    }

    public EventException(String message, Throwable cause) {
        super(message, cause);
    }

    public Throwable getCauseThrowable() {
        return getCause();
    }
}
