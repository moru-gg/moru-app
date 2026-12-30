package com.mojang.serialization;

import com.mojang.serialization.codecs.RecordCodecBuilder;
import java.util.function.Function;

public abstract class MapCodec<A> {
    public <O> RecordCodecBuilder<O> forGetter(Function<O, A> getter) {
        return null;
    }
}
