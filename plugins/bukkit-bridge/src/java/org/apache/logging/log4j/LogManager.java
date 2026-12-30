package org.apache.logging.log4j;

/** Minimal Log4j2 LogManager facade backed by java.util.logging. */
public final class LogManager {
    private LogManager() {}

    public static Logger getLogger(Class<?> clazz) {
        return getLogger(clazz == null ? "unknown" : clazz.getName());
    }

    public static Logger getLogger(String name) {
        final java.util.logging.Logger jul = java.util.logging.Logger.getLogger(name == null ? "unknown" : name);
        return new Logger() {
            @Override public void info(String message) { jul.info(message); }
            @Override public void warn(String message) { jul.warning(message); }
            @Override public void error(String message) { jul.severe(message); }
            @Override public void debug(String message) { jul.fine(message); }
            @Override public void trace(String message) { jul.finer(message); }
            @Override public void fatal(String message) { jul.severe(message); }
            @Override public void info(Object message) { info(String.valueOf(message)); }
            @Override public void error(Object message, Throwable throwable) {
                jul.log(java.util.logging.Level.SEVERE, String.valueOf(message), throwable);
            }
            @Override public boolean isDebugEnabled() { return jul.isLoggable(java.util.logging.Level.FINE); }
            @Override public String getName() { return jul.getName(); }
        };
    }
}
