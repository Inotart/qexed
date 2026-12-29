package org.slf4j;

/** Minimal SLF4J Logger stub delegating to java.util.logging for third-party jars. */
public interface Logger {
    String getName();
    boolean isTraceEnabled();
    boolean isDebugEnabled();
    boolean isInfoEnabled();
    boolean isWarnEnabled();
    boolean isErrorEnabled();
    void trace(String msg);
    default void trace(String format, Object arg) { trace(format); }
    default void trace(String format, Object... args) { trace(format); }
    void debug(String msg);
    void debug(String msg, Throwable t);
    void info(String msg);
    void info(String msg, Throwable t);
    void warn(String msg);
    void warn(String msg, Throwable t);
    void error(String msg);
    void error(String msg, Throwable t);
    default void debug(String format, Object... args) { debug(format); }
    default void info(String format, Object... args) { info(format); }
    default void warn(String format, Object... args) { warn(format); }
    default void error(String format, Object... args) { error(format); }
    default void debug(String format, Object arg) { debug(format); }
    default void info(String format, Object arg) { info(format); }
    default void warn(String format, Object arg) { warn(format); }
    default void error(String format, Object arg) { error(format); }
    default void debug(String format, Object arg1, Object arg2) { debug(format); }
    default void info(String format, Object arg1, Object arg2) { info(format); }
    default void warn(String format, Object arg1, Object arg2) { warn(format); }
    default void error(String format, Object arg1, Object arg2) { error(format); }
}
