package com.google.common.util.concurrent;

import java.util.concurrent.ThreadFactory;
import java.util.concurrent.atomic.AtomicInteger;

/** Guava ThreadFactoryBuilder subset for third-party jar loading. */
public final class ThreadFactoryBuilder {
    private String nameFormat;
    private Boolean daemon;
    private Integer priority;

    public ThreadFactoryBuilder setNameFormat(String format) { this.nameFormat = format; return this; }
    public ThreadFactoryBuilder setDaemon(Boolean daemon) { this.daemon = daemon; return this; }
    public ThreadFactoryBuilder setPriority(Integer priority) { this.priority = priority; return this; }

    public ThreadFactory build() {
        AtomicInteger counter = new AtomicInteger();
        return runnable -> {
            Thread thread = new Thread(runnable);
            if (nameFormat != null) thread.setName(String.format(nameFormat, counter.getAndIncrement()));
            if (daemon != null) thread.setDaemon(daemon);
            if (priority != null) thread.setPriority(priority);
            return thread;
        };
    }
}
