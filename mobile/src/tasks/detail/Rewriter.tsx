import { cn, useThemeColor } from "@misty-ui/mobile";
import type { RefObject } from "react";
import { TextInput, View, type TextInputInstance } from "react-native";
import type { Writing } from "../writing/useWriting";

export type Rewriting = { title: string; description: string; at: "title" | "description" };

/** The title and description as fields, saved together from the foot of the page. */
export function Rewriter({
  value,
  writing,
  input,
  onChange,
  onAt,
}: {
  value: Rewriting;
  /** The description, as the tools over the keyboard change it. */ writing: Writing;
  input: RefObject<TextInputInstance | null>;
  onChange: (value: Rewriting) => void;
  /** The field that is being written in. */ onAt: (at: Rewriting["at"]) => void;
}) {
  const muted = useThemeColor("cream-muted");
  const bright = useThemeColor("cream-bright");
  return (
    <View className="px-4 pb-2">
      <TextInput
        multiline
        submitBehavior="blurAndSubmit"
        scrollEnabled={false}
        autoFocus={value.at === "title"}
        value={value.title}
        onChangeText={(title) => onChange({ ...value, title })}
        onFocus={() => onAt("title")}
        placeholder="Task title"
        accessibilityLabel="Task title"
        placeholderTextColor={muted}
        selectionColor={bright}
        maxLength={240}
        className="font-sans text-[20px] font-semibold text-cream-bright"
      />
      <WritingField
        writing={writing}
        input={input}
        autoFocus={value.at === "description"}
        onFocus={() => onAt("description")}
        label="Description"
        prompt="Add description…"
        className="mt-3 min-h-24"
      />
    </View>
  );
}

/** A field of Markdown that grows with its words. `WritingBar` has the tools for it. */
export function WritingField({
  writing,
  input,
  label,
  prompt,
  autoFocus,
  onFocus,
  className,
}: {
  writing: Writing;
  input: RefObject<TextInputInstance | null>;
  label: string;
  prompt: string;
  autoFocus?: boolean;
  onFocus?: () => void;
  className?: string;
}) {
  const muted = useThemeColor("cream-muted");
  const bright = useThemeColor("cream-bright");
  return (
    <TextInput
      ref={input}
      multiline
      scrollEnabled={false}
      autoFocus={autoFocus}
      value={writing.written.text}
      onChangeText={writing.typed}
      onSelectionChange={({ nativeEvent: { selection } }) =>
        writing.selected(selection.start, selection.end)
      }
      onFocus={onFocus}
      placeholder={prompt}
      accessibilityLabel={label}
      placeholderTextColor={muted}
      selectionColor={bright}
      className={cn("font-sans text-[16px] text-cream", className)}
    />
  );
}
