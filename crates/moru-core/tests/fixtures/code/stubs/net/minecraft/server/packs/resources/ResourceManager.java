package net.minecraft.server.packs.resources;

import java.util.Map;
import java.util.function.Predicate;
import net.minecraft.resources.ResourceLocation;

public interface ResourceManager {
    Map<ResourceLocation, Resource> listResources(String folder, Predicate<ResourceLocation> filter);
}
