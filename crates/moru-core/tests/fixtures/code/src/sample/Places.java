package sample;

import java.util.List;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.Tooltip;
import net.minecraft.network.chat.Component;
import net.minecraft.world.item.Item;

/** Where a text stands: on a button, in a tooltip, or nobody can say. */
public class Places extends Item {
    Button save() {
        return Button.builder(Component.literal("Save the route"), null)
                .tooltip(Tooltip.create(Component.literal("Keeps it for this world"))).build();
    }

    Button own() {
        Own own = new Own(Component.literal("Start"));
        own.setMessage(Component.literal("Stop"));
        return own;
    }

    @Override
    public void appendHoverText(Object stack, List<Component> lines) {
        lines.add(Component.literal("Hold it to see where it leads"));
        more(lines);
        lines.add(either("Leads to the tooltip"));
        lines.add(Component.literal("Forget the route"));
    }

    private void more(List<Component> lines) {
        lines.add(Component.literal("Stops: " + lines.size()));
    }

    /** What this makes goes to a button and to a tooltip, and nobody knows which text is for which. */
    private Component either(String text) {
        return Component.literal(text);
    }

    Button forget() {
        return Button.builder(either("Leads to the button"), null).build();
    }

    /** Written twice, and once it is on a button. */
    Button again() {
        return Button.builder(Component.literal("Forget the route"), null).build();
    }

    void drawn(GuiGraphics graphics, Font font) {
        graphics.drawString(font, "No route yet", 0, 0, -1);
    }

    private static class Own extends Button {
        Own(Component text) {
            super(20, text);
        }
    }
}
