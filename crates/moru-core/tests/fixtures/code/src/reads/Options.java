package reads;

import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraftforge.common.config.Config;

/** Settings that Forge 1.12 fills by their annotations. */
@Config(modid = "reads")
public class Options {
    public static final Messages messages = new Messages();
    @Config.Name("On Join")
    public static String greeting = "";

    public static class Messages {
        public String farewell = "";
    }

    static void draw(GuiGraphics graphics, Font font) {
        graphics.drawString(font, greeting, 0, 0, -1);
        graphics.drawString(font, messages.farewell, 0, 9, -1);
    }
}
