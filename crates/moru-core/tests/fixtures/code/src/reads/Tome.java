package reads;

import com.mojang.serialization.Codec;
import com.mojang.serialization.codecs.RecordCodecBuilder;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.ComponentSerialization;
import net.minecraft.world.item.crafting.RecipeSerializer;

/** What a codec reads for the game: only the getters say which value is which. */
record Tome(String title, String spell, Component words) {
    static class Serializer implements RecipeSerializer<Tome> {
        static final Codec<Tome> CODEC = RecordCodecBuilder.of(
                Codec.STRING.fieldOf("title").forGetter(Tome::title),
                Codec.STRING.fieldOf("spell").forGetter(Tome::spell),
                ComponentSerialization.CODEC.fieldOf("words").forGetter(Tome::words));
    }

    void draw(GuiGraphics graphics, Font font) {
        graphics.drawString(font, title, 0, 0, -1);
    }

    boolean isFire() {
        return spell.equals("fire");
    }
}
