package net.minecraftforge.common.config;

import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;

@Retention(RetentionPolicy.RUNTIME)
public @interface Config {
    String modid();

    @Retention(RetentionPolicy.RUNTIME)
    @interface Name {
        String value();
    }
}
