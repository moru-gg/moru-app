package reads;

import java.io.BufferedReader;
import java.io.IOException;
import java.io.InputStreamReader;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphics;
import org.w3c.dom.Document;
import org.w3c.dom.Element;

/** Files in the mod itself, by names that are put together. */
public class Scroll {
    private String story;
    private String chapter;

    void open(String language) throws IOException {
        String folder = "/assets/reads/text/" + language + "_";
        String name = folder + "story.txt";
        try (BufferedReader reader = new BufferedReader(new InputStreamReader(Scroll.class.getResourceAsStream(name)))) {
            story = reader.readLine();
        }
    }

    void openGuide() throws Exception {
        var builder = javax.xml.parsers.DocumentBuilderFactory.newInstance().newDocumentBuilder();
        Document guide = builder.parse(Scroll.class.getResourceAsStream("/assets/reads/guide.xml"));
        Element page = (Element) guide.getElementsByTagName("page").item(0);
        chapter = page.getElementsByTagName("text").item(0).getTextContent();
    }

    void draw(GuiGraphics graphics, Font font) {
        graphics.drawString(font, story, 0, 0, -1);
        graphics.drawString(font, chapter, 0, 9, -1);
    }
}
