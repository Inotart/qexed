package com.qexed.pyrpc.api;

import java.util.List;

/** Minimal cross-plugin RPC codec contract. */
public interface PyrpcCodec<T> {
    T decode(List<Object> input) throws Exception;
    List<Object> encode(T value) throws Exception;
}
