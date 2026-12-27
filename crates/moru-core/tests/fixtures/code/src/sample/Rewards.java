package sample;

import com.google.gson.Gson;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.google.gson.annotations.SerializedName;
import com.google.gson.reflect.TypeToken;
import java.io.File;
import java.io.FileReader;
import java.io.IOException;
import java.io.Reader;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.resources.ResourceLocation;
import net.minecraftforge.fml.loading.FMLPaths;
import stanhebben.zenscript.annotations.ZenClass;
import stanhebben.zenscript.annotations.ZenMethod;
import stanhebben.zenscript.annotations.ZenSetter;

/** Texts whoever makes a modpack writes into files, and what becomes of them. */
public class Rewards {
    private static final File FOLDER = new File(FMLPaths.CONFIGDIR.get().toFile(), "sample");
    private static final List<Reward> ALL = new ArrayList<>();
    private String greeting;
    private String notes;

    /** One file into objects. */
    void load() throws IOException {
        try (Reader reader = new FileReader(new File(FOLDER, "rewards.json"))) {
            List<Reward> read = new Gson().fromJson(reader, new TypeToken<List<Reward>>() {}.getType());
            ALL.addAll(read);
        }
    }

    /** All files of a folder, asked by names. */
    void pages() throws IOException {
        for (File file : new File(FOLDER, "pages").listFiles()) {
            JsonObject page = JsonParser.parseReader(new FileReader(file)).getAsJsonObject();
            if (!string(page, "kind").equals("hidden")) {
                greeting = string(page.getAsJsonObject("header"), "greeting");
            }
        }
    }

    /** Everybody's own way to ask, which has to be told apart by who asks. */
    private static String string(JsonObject json, String name) {
        return json.get(name).getAsString();
    }

    /** A file that is one text. */
    void notes() throws IOException {
        notes = Files.readString(FMLPaths.CONFIGDIR.get().resolve("sample/notes.txt"));
    }

    void draw(GuiGraphics graphics, Font font) {
        graphics.drawString(font, greeting, 0, 0, -1);
        graphics.drawString(font, notes, 0, 9, -1);
        for (Reward reward : ALL) {
            graphics.drawString(font, reward.title, 0, 18, -1);
            graphics.drawString(font, reward.icon.label, 0, 27, -1);
        }
    }

    static class Reward {
        String id;
        @SerializedName("name")
        String title;
        Icon icon;
        transient String cached;

        ResourceLocation id() {
            return new ResourceLocation("sample", id);
        }
    }

    static class Icon {
        String label;
    }

    @ZenClass("mods.sample.Rewards")
    public static class Script {
        private final Reward reward = new Reward();

        @ZenMethod
        public static void add(String id, int cost, String title) {
            Reward reward = new Reward();
            reward.id = id;
            reward.title = title;
            ALL.add(reward);
        }

        @ZenSetter("label")
        public void setLabel(String label) {
            reward.icon.label = label;
        }
    }
}
