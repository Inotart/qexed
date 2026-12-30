package org.apache.logging.log4j;

/** Minimal Log4j2 logger facade for third-party jar loading. */
public interface Logger {
    void info(String message);
    void warn(String message);
    void error(String message);
    void debug(String message);
    void trace(String message);
    void fatal(String message);
    void info(Object message);
    void error(Object message, Throwable throwable);
    boolean isDebugEnabled();
    String getName();
}
