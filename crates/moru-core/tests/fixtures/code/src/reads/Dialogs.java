package reads;

import com.google.gson.JsonDeserializationContext;
import com.google.gson.JsonDeserializer;
import com.google.gson.JsonElement;
import com.google.gson.reflect.TypeToken;
import java.lang.reflect.Type;
import java.util.List;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.network.chat.Component;

/** A line is not filled by its fields: a class of the mod reads it. */
public class Dialogs implements Registry<Dialogs.Dialog> {
    static Dialog open;

    static class Dialog {
        List<Line> lines;
    }

    static class Line {
        final Component text;

        Line(Component text) {
            this.text = text;
        }
    }

    static class LineReader implements JsonDeserializer<Line> {
        @Override
        public Line deserialize(JsonElement json, Type type, JsonDeserializationContext context) {
            return new Line(Component.literal(json.getAsString()));
        }
    }

    @Override
    public String folder() {
        return "dialogs";
    }

    @Override
    public TypeToken<Dialog> type() {
        return TypeToken.get(Dialog.class);
    }

    @Override
    public void add(Dialog one) {
        open = one;
    }

    static void draw(GuiGraphics graphics, Font font) {
        for (Line line : open.lines) {
            graphics.drawString(font, line.text, 0, 0, -1);
        }
    }
}
