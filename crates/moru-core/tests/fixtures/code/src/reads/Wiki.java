package reads;

import java.io.BufferedReader;
import java.io.IOException;
import java.util.HashMap;
import java.util.Map;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.resources.FileToIdConverter;
import net.minecraft.resources.ResourceLocation;
import net.minecraft.server.packs.resources.Resource;
import net.minecraft.server.packs.resources.ResourceManager;
import net.minecraft.server.packs.resources.SimplePreparableReloadListener;
import net.minecraft.util.profiling.ProfilerFiller;

/** Whole files in every mod, read in one half and kept in the other. */
public class Wiki extends SimplePreparableReloadListener<Map<ResourceLocation, String>> {
    private static final FileToIdConverter FILES = new FileToIdConverter("wiki", ".md");
    private static Map<ResourceLocation, String> pages = new HashMap<>();

    @Override
    protected Map<ResourceLocation, String> prepare(ResourceManager manager, ProfilerFiller profiler) {
        Map<ResourceLocation, String> read = new HashMap<>();
        for (Map.Entry<ResourceLocation, Resource> file : FILES.listMatchingResources(manager).entrySet()) {
            try (BufferedReader reader = file.getValue().openAsReader()) {
                read.put(file.getKey(), reader.readLine());
            } catch (IOException e) {
                throw new IllegalStateException(e);
            }
        }
        return read;
    }

    @Override
    protected void apply(Map<ResourceLocation, String> read, ResourceManager manager, ProfilerFiller profiler) {
        pages = read;
    }

    static void draw(GuiGraphics graphics, Font font, ResourceLocation page) {
        graphics.drawString(font, pages.get(page), 0, 0, -1);
    }
}
