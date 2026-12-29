package com.google.common.base;

import java.util.ArrayList;
import java.util.List;

/** Guava Splitter subset for third-party jar loading. */
public final class Splitter {
    private final String separator;
    private final boolean omitEmpty;

    private Splitter(String separator, boolean omitEmpty) {
        this.separator = separator;
        this.omitEmpty = omitEmpty;
    }

    public static Splitter on(String separator) { return new Splitter(separator, false); }
    public static Splitter on(char separator) { return new Splitter(String.valueOf(separator), false); }
    public Splitter omitEmptyStrings() { return new Splitter(separator, true); }
    public Splitter trimResults() { return this; }

    public List<String> splitToList(CharSequence sequence) {
        List<String> out = new ArrayList<>();
        if (sequence == null) return out;
        String text = sequence.toString();
        int from = 0;
        while (from <= text.length()) {
            int idx = text.indexOf(separator, from);
            String part = text.substring(from, idx < 0 ? text.length() : idx);
            if (!omitEmpty || !part.isEmpty()) out.add(part);
            if (idx < 0) break;
            from = idx + separator.length();
        }
        return out;
    }

    public Iterable<String> split(CharSequence sequence) { return splitToList(sequence); }
}
