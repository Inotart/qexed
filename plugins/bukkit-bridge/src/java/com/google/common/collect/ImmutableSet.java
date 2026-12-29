package com.google.common.collect;

import java.util.Arrays;
import java.util.LinkedHashSet;
import java.util.Set;

/** Guava ImmutableSet subset for third-party jar loading. */
public final class ImmutableSet<E> extends LinkedHashSet<E> {    public static <E> ImmutableSet<E> of(E a1, E a2) { ImmutableSet<E> out = new ImmutableSet<>(); out.add(a1); out.add(a2); return out; }     public static <E> ImmutableSet<E> of(E a1, E a2, E a3) { ImmutableSet<E> out = new ImmutableSet<>(); out.add(a1); out.add(a2); out.add(a3); return out; }     public static <E> ImmutableSet<E> of(E a1, E a2, E a3, E a4) { ImmutableSet<E> out = new ImmutableSet<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); return out; }     public static <E> ImmutableSet<E> of(E a1, E a2, E a3, E a4, E a5) { ImmutableSet<E> out = new ImmutableSet<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); return out; }     public static <E> ImmutableSet<E> of(E a1, E a2, E a3, E a4, E a5, E a6) { ImmutableSet<E> out = new ImmutableSet<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); out.add(a6); return out; }     public static <E> ImmutableSet<E> of(E a1, E a2, E a3, E a4, E a5, E a6, E a7) { ImmutableSet<E> out = new ImmutableSet<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); out.add(a6); out.add(a7); return out; }     public static <E> ImmutableSet<E> of(E a1, E a2, E a3, E a4, E a5, E a6, E a7, E a8) { ImmutableSet<E> out = new ImmutableSet<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); out.add(a6); out.add(a7); out.add(a8); return out; }     public static <E> ImmutableSet<E> of(E a1, E a2, E a3, E a4, E a5, E a6, E a7, E a8, E a9) { ImmutableSet<E> out = new ImmutableSet<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); out.add(a6); out.add(a7); out.add(a8); out.add(a9); return out; }     public static <E> ImmutableSet<E> of(E a1, E a2, E a3, E a4, E a5, E a6, E a7, E a8, E a9, E a10) { ImmutableSet<E> out = new ImmutableSet<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); out.add(a6); out.add(a7); out.add(a8); out.add(a9); out.add(a10); return out; }     public static <E> ImmutableSet<E> of(E a1, E a2, E a3, E a4, E a5, E a6, E a7, E a8, E a9, E a10, E a11) { ImmutableSet<E> out = new ImmutableSet<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); out.add(a6); out.add(a7); out.add(a8); out.add(a9); out.add(a10); out.add(a11); return out; }    @SafeVarargs
    public static <E> ImmutableSet<E> of(E... elements) {
        ImmutableSet<E> out = new ImmutableSet<>();
        out.addAll(Arrays.asList(elements));
        return out;
    }

    public static <E> ImmutableSet<E> copyOf(java.util.Collection<? extends E> elements) {
        ImmutableSet<E> out = new ImmutableSet<>();
        out.addAll(elements);
        return out;
    }

    public static <E> ImmutableSet<E> copyOf(Iterable<? extends E> elements) {
        ImmutableSet<E> out = new ImmutableSet<>();
        for (E element : elements) out.add(element);
        return out;
    }

    public static <E> Builder<E> builder() { return new Builder<>(); }

    public static final class Builder<E> {
        private final Set<E> items = new LinkedHashSet<>();
        public Builder<E> add(E element) { items.add(element); return this; }
        public Builder<E> addAll(Iterable<? extends E> elements) {
            for (E element : elements) items.add(element);
            return this;
        }
        public ImmutableSet<E> build() { return copyOf(items); }
    }
}