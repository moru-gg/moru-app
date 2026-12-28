package net.minecraft.network.chat;

import net.minecraft.ChatFormatting;

public class MutableComponent implements Component {
    public MutableComponent append(String text) {
        return this;
    }

    public MutableComponent copy() {
        return this;
    }

    public MutableComponent withStyle(ChatFormatting format) {
        return this;
    }
}
