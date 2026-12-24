import type { Held, Modifier } from "@misty/work/keys/held_keys";
import { ArrowKeys, EditBar, EditBarGap, IconButton, KeyCap, ModifierKeys } from "@misty/ui-native";
import { IndentDecrease, IndentIncrease, WrapText } from "lucide-react-native";
import type { RefObject } from "react";
import { Platform, View } from "react-native";
import type { DocumentEditorHandle } from "@/editor/DocumentEditor";
import { KeyboardButton } from "@/shell/KeyboardButton";
import { toggleWordWrap, useWordWrap } from "./word_wrap";

/** What code is full of and a phone's keyboard hides. */
const signs = ["(", "[", "{", '"', "'", "`", "<", ">", "/", "=", ";", ":", "_", "|", "&", "$"];
const apple = Platform.OS === "ios";
const modifiers: Modifier[] = apple ? ["meta", "shift", "alt", "ctrl"] : ["ctrl", "shift", "alt"];
const arrowNames = { left: "ArrowLeft", up: "ArrowUp", down: "ArrowDown", right: "ArrowRight" };

/** The keys a phone's keyboard doesn't have, and what it makes hard to type in code. */
export function CodeKeys({ editor, held, onTap }: { editor: RefObject<DocumentEditorHandle | null>; held: Held; onTap: (key: Modifier) => void }) {
  const wrap = useWordWrap((store) => store.wrap);
  const key = (name: string) => editor.current?.key(name);
  return (
    <View className="border-t-[0.5px] border-charcoal-border bg-charcoal-bg pt-1">
      <EditBar label="Code keys" end={<KeyboardButton onShow={(on) => editor.current?.focus(on)} />}>
        <ModifierKeys keys={modifiers} signs={apple} held={held} onTap={onTap} />
        <EditBarGap />
        <ArrowKeys onPress={(to) => key(arrowNames[to])} />
        <EditBarGap />
        <KeyCap label="tab" spoken="Tab" onPress={() => key("Tab")} />
        <KeyCap label="esc" spoken="Escape" onPress={() => key("Escape")} />
        <KeyCap label="home" spoken="Start of the line" onPress={() => key("Home")} />
        <KeyCap label="end" spoken="End of the line" onPress={() => key("End")} />
        <EditBarGap />
        <IconButton label="Indent less" icon={IndentDecrease} onPress={() => editor.current?.indent(true)} />
        <IconButton label="Indent" icon={IndentIncrease} onPress={() => editor.current?.indent(false)} />
        <IconButton label="Word wrap" icon={WrapText} active={wrap} onPress={toggleWordWrap} />
        <EditBarGap />
        {signs.map((sign) => (
          <KeyCap key={sign} label={sign} spoken={`Type ${sign}`} onPress={() => editor.current?.type(sign)} />
        ))}
      </EditBar>
    </View>
  );
}
