package com.google.common.collect;

import java.util.Arrays;
import java.util.HashSet;
import java.util.Set;

/** Guava Sets subset for third-party jar loading. */
public final class Sets {
    private Sets() {}

    @SafeVarargs
    public static <E> HashSet<E> newHashSet(E... elements) {
        return new HashSet<>(Arrays.asList(elements));
    }

    public static <E> HashSet<E> newHashSet() { return new HashSet<>(); }
}
