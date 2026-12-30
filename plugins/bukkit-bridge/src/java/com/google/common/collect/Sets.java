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

    public static <E> HashSet<E> newHashSet(Iterable<? extends E> elements) {
        HashSet<E> set = new HashSet<>();
        for (E element : elements) set.add(element);
        return set;
    }
}
