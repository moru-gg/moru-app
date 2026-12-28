package com.mojang.serialization;

import com.mojang.serialization.codecs.PrimitiveCodec;

public interface Codec<A> {
    PrimitiveCodec<String> STRING = null;

    MapCodec<A> fieldOf(String name);
}
