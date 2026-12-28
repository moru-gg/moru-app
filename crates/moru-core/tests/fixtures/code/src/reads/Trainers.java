package reads;

import com.google.gson.Gson;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;

/** Where the trainers are is said from the folder of their mobs, which somebody else knows. */
public class Trainers {
    static class Trainer {
        String name;
    }

    static void draw(GuiGraphics graphics, Font font, Path mobs) throws IOException {
        Path file = mobs.resolve("../../trainers").resolve("first.json");
        Trainer trainer = new Gson().fromJson(Files.newBufferedReader(file), Trainer.class);
        graphics.drawString(font, trainer.name, 0, 0, -1);
    }
}
