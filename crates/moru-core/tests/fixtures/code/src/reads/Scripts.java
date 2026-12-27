package reads;

import com.bloodnbonesgaming.lib.util.script.ScriptMethodDocumentation;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import stanhebben.zenscript.annotations.ZenCaster;
import stanhebben.zenscript.annotations.ZenMethod;

/** What scripts can call: methods with a mark, and all of what one of those gives. */
public class Scripts {
    private static final Tips TIPS = new Tips();
    private static Words sign;

    @ScriptMethodDocumentation
    public static Tips tips() {
        return TIPS;
    }

    public static class Tips {
        private String tip;

        public void addTip(String tip) {
            this.tip = tip;
        }
    }

    /** The scripts give a text where this is asked for. */
    public static class Words {
        private final String said;

        private Words(String said) {
            this.said = said;
        }

        @ZenCaster
        public static Words of(String text) {
            return new Words(text);
        }
    }

    @ZenMethod
    public static void setSign(Words words) {
        sign = words;
    }

    static void draw(GuiGraphics graphics, Font font) {
        graphics.drawString(font, TIPS.tip, 0, 0, -1);
        graphics.drawString(font, sign.said, 0, 9, -1);
    }
}
