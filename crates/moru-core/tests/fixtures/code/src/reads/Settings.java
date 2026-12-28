package reads;

import com.google.gson.Gson;
import java.io.File;
import java.io.FileReader;
import java.io.IOException;
import java.util.Map;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraftforge.fml.loading.FMLPaths;

/** Each class of settings has a file of its own, but only the one above them reads. */
abstract class Settings {
    abstract String name();

    Settings read() throws IOException {
        File folder = new File(FMLPaths.CONFIGDIR.get().toFile(), "reads");
        return new Gson().fromJson(new FileReader(new File(folder, name() + ".json")), getClass());
    }

    static class Traders extends Settings {
        Map<String, String> voices;

        @Override
        String name() {
            return "traders";
        }

        void draw(GuiGraphics graphics, Font font, String who) {
            graphics.drawString(font, voices.get(who), 0, 0, -1);
        }
    }

    static class Rules extends Settings {
        String mode;

        @Override
        String name() {
            return "rules";
        }

        boolean isHard() {
            return mode.equals("hard");
        }
    }
}
