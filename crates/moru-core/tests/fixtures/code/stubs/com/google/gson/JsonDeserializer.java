package com.google.gson;

import java.lang.reflect.Type;

public interface JsonDeserializer<T> {
    T deserialize(JsonElement json, Type type, JsonDeserializationContext context);
}
