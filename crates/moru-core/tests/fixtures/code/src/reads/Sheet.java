package reads;

import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.io.IOException;
import java.nio.file.Files;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraftforge.fml.loading.FMLPaths;

/** Looks every name up with a method of its own. */
public class Sheet {
    private final JsonObject json;

    Sheet() throws IOException {
        var file = FMLPaths.CONFIGDIR.get().resolve("reads/sheet.json");
        json = JsonParser.parseReader(Files.newBufferedReader(file)).getAsJsonObject();
    }

    String text(String name) {
        return json.get(name).getAsString();
    }

    void draw(GuiGraphics graphics, Font font) {
        graphics.drawString(font, text("heading"), 0, 0, -1);
        graphics.drawString(font, text("footer"), 0, 10, -1);
    }
}
