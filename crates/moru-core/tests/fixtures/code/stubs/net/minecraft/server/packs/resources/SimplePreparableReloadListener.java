package net.minecraft.server.packs.resources;

import net.minecraft.util.profiling.ProfilerFiller;

public abstract class SimplePreparableReloadListener<T> {
    protected abstract T prepare(ResourceManager manager, ProfilerFiller profiler);

    protected abstract void apply(T read, ResourceManager manager, ProfilerFiller profiler);
}
