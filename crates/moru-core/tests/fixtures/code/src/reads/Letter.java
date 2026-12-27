package reads;

import java.io.IOException;
import java.nio.file.Files;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.nbt.CompoundTag;
import net.minecraftforge.fml.loading.FMLPaths;

/** A text that goes into an item, and comes out of it when somebody looks. */
public class Letter {
    static void write(CompoundTag item) throws IOException {
        item.putString("note", Files.readString(FMLPaths.CONFIGDIR.get().resolve("reads/letter.txt")));
    }

    static void draw(GuiGraphics graphics, Font font, CompoundTag item) {
        graphics.drawString(font, item.getString("note"), 0, 0, -1);
    }
}
