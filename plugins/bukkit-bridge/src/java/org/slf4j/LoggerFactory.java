package org.slf4j;

import java.util.concurrent.ConcurrentHashMap;
import java.util.logging.Level;

/** Minimal SLF4J LoggerFactory stub backed by JUL. */
public final class LoggerFactory {
    private static final ConcurrentHashMap<String, Logger> LOGGERS = new ConcurrentHashMap<>();

    private LoggerFactory() {}

    public static Logger getLogger(String name) {
        return LOGGERS.computeIfAbsent(name, JulLogger::new);
    }

    public static Logger getLogger(Class<?> clazz) {
        return getLogger(clazz == null ? "unknown" : clazz.getName());
    }

    private static final class JulLogger implements Logger {
        private final java.util.logging.Logger delegate;

        JulLogger(String name) { delegate = java.util.logging.Logger.getLogger(name); }

        @Override public String getName() { return delegate.getName(); }
        @Override public boolean isTraceEnabled() { return delegate.isLoggable(Level.FINER); }
        @Override public boolean isDebugEnabled() { return delegate.isLoggable(Level.FINE); }
        @Override public boolean isInfoEnabled() { return delegate.isLoggable(Level.INFO); }
        @Override public boolean isWarnEnabled() { return delegate.isLoggable(Level.WARNING); }
        @Override public boolean isErrorEnabled() { return delegate.isLoggable(Level.SEVERE); }
        @Override public void trace(String msg) { delegate.finer(msg); }
        @Override public void debug(String msg) { delegate.fine(msg); }
        @Override public void debug(String msg, Throwable t) { delegate.log(Level.FINE, msg, t); }
        @Override public void info(String msg) { delegate.info(msg); }
        @Override public void info(String msg, Throwable t) { delegate.log(Level.INFO, msg, t); }
        @Override public void warn(String msg) { delegate.warning(msg); }
        @Override public void warn(String msg, Throwable t) { delegate.log(Level.WARNING, msg, t); }
        @Override public void error(String msg) { delegate.severe(msg); }
        @Override public void error(String msg, Throwable t) { delegate.log(Level.SEVERE, msg, t); }
    }
}
