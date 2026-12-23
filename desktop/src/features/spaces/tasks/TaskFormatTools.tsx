import { useEditorState, type Editor } from "@tiptap/react";
import {
  Bold,
  Code,
  Heading2,
  Italic,
  Link2,
  List,
  ListChecks,
  ListOrdered,
  Quote,
  SquareCode,
  Strikethrough,
} from "lucide-react";
import { useState } from "react";
import { FormatBar, FormatBarGap, FormatButton, Input } from "@misty/ui";

export function FormatTools({ editor }: { editor: Editor }) {
  const [linking, setLinking] = useState<string | null>(null);
  const active = useEditorState({
    editor,
    selector: ({ editor: current }) => ({
      bold: current.isActive("bold"),
      italic: current.isActive("italic"),
      strike: current.isActive("strike"),
      code: current.isActive("code"),
      link: current.isActive("link"),
      heading: current.isActive("heading", { level: 2 }),
      bullet: current.isActive("bulletList"),
      ordered: current.isActive("orderedList"),
      tasks: current.isActive("taskList"),
      quote: current.isActive("blockquote"),
      block: current.isActive("codeBlock"),
    }),
  });
  const chain = () => editor.chain().focus();
  if (linking !== null)
    return (
      <FormatBar label="Link">
        <div className="w-60">
          <Input
            variant="compact"
            autoFocus
            value={linking}
            placeholder="Paste a link"
            aria-label="Link"
            onChange={(event) => setLinking(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                const raw = linking.trim();
                const href = !raw ? "" : /^[a-z][a-z0-9+.-]*:/i.test(raw) ? raw : `https://${raw}`;
                if (href) chain().extendMarkRange("link").setLink({ href }).run();
                else chain().extendMarkRange("link").unsetLink().run();
                setLinking(null);
              } else if (event.key === "Escape") {
                event.preventDefault();
                setLinking(null);
                editor.commands.focus();
              }
            }}
          />
        </div>
      </FormatBar>
    );
  return (
    <FormatBar label="Format text">
      <FormatButton
        label="Heading"
        pressed={active.heading}
        onPress={() => chain().toggleHeading({ level: 2 }).run()}
      >
        <Heading2 />
      </FormatButton>
      <FormatButton
        label="Bulleted list"
        shortcut="⌘⇧8"
        pressed={active.bullet}
        onPress={() => chain().toggleBulletList().run()}
      >
        <List />
      </FormatButton>
      <FormatButton
        label="Numbered list"
        shortcut="⌘⇧9"
        pressed={active.ordered}
        onPress={() => chain().toggleOrderedList().run()}
      >
        <ListOrdered />
      </FormatButton>
      <FormatButton
        label="Checklist"
        shortcut="⌘⇧7"
        pressed={active.tasks}
        onPress={() => chain().toggleTaskList().run()}
      >
        <ListChecks />
      </FormatButton>
      <FormatButton
        label="Quote"
        pressed={active.quote}
        onPress={() => chain().toggleBlockquote().run()}
      >
        <Quote />
      </FormatButton>
      <FormatButton
        label="Code block"
        pressed={active.block}
        onPress={() => chain().toggleCodeBlock().run()}
      >
        <SquareCode />
      </FormatButton>
      <FormatBarGap />
      <FormatButton
        label="Bold"
        shortcut="⌘B"
        pressed={active.bold}
        onPress={() => chain().toggleBold().run()}
      >
        <Bold />
      </FormatButton>
      <FormatButton
        label="Italic"
        shortcut="⌘I"
        pressed={active.italic}
        onPress={() => chain().toggleItalic().run()}
      >
        <Italic />
      </FormatButton>
      <FormatButton
        label="Strikethrough"
        shortcut="⌘⇧X"
        pressed={active.strike}
        onPress={() => chain().toggleStrike().run()}
      >
        <Strikethrough />
      </FormatButton>
      <FormatButton
        label="Code"
        shortcut="⌘E"
        pressed={active.code}
        onPress={() => chain().toggleCode().run()}
      >
        <Code />
      </FormatButton>
      <FormatButton
        label="Link"
        shortcut="⌘K"
        pressed={active.link}
        onPress={() => setLinking((editor.getAttributes("link").href as string | undefined) ?? "")}
      >
        <Link2 />
      </FormatButton>
    </FormatBar>
  );
}
