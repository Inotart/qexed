package com.google.common.collect;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

/** Guava ImmutableList subset for third-party jar loading. */
public final class ImmutableList<E> extends ArrayList<E> {    public static <E> ImmutableList<E> of(E a1, E a2) { ImmutableList<E> out = new ImmutableList<>(); out.add(a1); out.add(a2); return out; }     public static <E> ImmutableList<E> of(E a1, E a2, E a3) { ImmutableList<E> out = new ImmutableList<>(); out.add(a1); out.add(a2); out.add(a3); return out; }     public static <E> ImmutableList<E> of(E a1, E a2, E a3, E a4) { ImmutableList<E> out = new ImmutableList<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); return out; }     public static <E> ImmutableList<E> of(E a1, E a2, E a3, E a4, E a5) { ImmutableList<E> out = new ImmutableList<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); return out; }     public static <E> ImmutableList<E> of(E a1, E a2, E a3, E a4, E a5, E a6) { ImmutableList<E> out = new ImmutableList<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); out.add(a6); return out; }     public static <E> ImmutableList<E> of(E a1, E a2, E a3, E a4, E a5, E a6, E a7) { ImmutableList<E> out = new ImmutableList<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); out.add(a6); out.add(a7); return out; }     public static <E> ImmutableList<E> of(E a1, E a2, E a3, E a4, E a5, E a6, E a7, E a8) { ImmutableList<E> out = new ImmutableList<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); out.add(a6); out.add(a7); out.add(a8); return out; }     public static <E> ImmutableList<E> of(E a1, E a2, E a3, E a4, E a5, E a6, E a7, E a8, E a9) { ImmutableList<E> out = new ImmutableList<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); out.add(a6); out.add(a7); out.add(a8); out.add(a9); return out; }     public static <E> ImmutableList<E> of(E a1, E a2, E a3, E a4, E a5, E a6, E a7, E a8, E a9, E a10) { ImmutableList<E> out = new ImmutableList<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); out.add(a6); out.add(a7); out.add(a8); out.add(a9); out.add(a10); return out; }     public static <E> ImmutableList<E> of(E a1, E a2, E a3, E a4, E a5, E a6, E a7, E a8, E a9, E a10, E a11) { ImmutableList<E> out = new ImmutableList<>(); out.add(a1); out.add(a2); out.add(a3); out.add(a4); out.add(a5); out.add(a6); out.add(a7); out.add(a8); out.add(a9); out.add(a10); out.add(a11); return out; }    @SafeVarargs
    public static <E> ImmutableList<E> of(E... elements) {
        ImmutableList<E> out = new ImmutableList<>();
        out.addAll(Arrays.asList(elements));
        return out;
    }

    public static <E> ImmutableList<E> copyOf(Iterable<? extends E> elements) {
        ImmutableList<E> out = new ImmutableList<>();
        for (E element : elements) out.add(element);
        return out;
    }

    @SafeVarargs
    public static <E> ImmutableList<E> copyOf(E... elements) {
        ImmutableList<E> out = new ImmutableList<>();
        out.addAll(Arrays.asList(elements));
        return out;
    }

    public static <E> Builder<E> builder() { return new Builder<>(); }

    public static final class Builder<E> {
        private final List<E> items = new ArrayList<>();
        public Builder<E> add(E element) { items.add(element); return this; }
        public Builder<E> addAll(Iterable<? extends E> elements) {
            for (E e : elements) items.add(e);
            return this;
        }
        public ImmutableList<E> build() { return copyOf(items); }
    }
}