import { writtenHref } from "@misty/core/tasks/taskWriting";
import {
  ActionSheet,
  afterSheet,
  ConfirmSheet,
  EditBar,
  EditBarGap,
  Field,
  IconButton,
  Notice,
  readingWidth,
  SuggestionRows,
  usePaneWidth,
  type ActionRow,
} from "@misty-ui/mobile";
import {
  AtSign,
  Bold,
  Braces,
  Code,
  Columns2,
  Heading,
  Image,
  Italic,
  Link,
  List,
  ListChecks,
  ListOrdered,
  Pilcrow,
  Plus,
  Rows2,
  SquareCode,
  Strikethrough,
  Table,
  TextQuote,
  Trash2,
} from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { Face } from "@/features/spaces/chats/Face";
import { askedFor, withMention } from "@/features/spaces/chats/mention";
import { heading, markLines, wrap, type Written } from "@/features/library/edit/markdown";
import { me, useChats } from "@/state/chatStore";
import {
  changeTable,
  codeAt,
  codeBlock,
  linkAt,
  newTable,
  pictureAt,
  placeInTable,
  putWords,
  setLanguage,
  setLink,
  setPicture,
  type TableChange,
} from "./marks";
import type { Writing } from "./useWriting";

const tableRows: { change: TableChange; label: string; danger?: boolean; column?: boolean }[] = [
  { change: "row-above", label: "Row above" },
  { change: "row-below", label: "Row below" },
  { change: "column-before", label: "Column before", column: true },
  { change: "column-after", label: "Column after", column: true },
  { change: "delete-row", label: "Delete row" },
  { change: "delete-column", label: "Delete column", column: true },
  { change: "delete-table", label: "Delete table", danger: true },
];

/** People to finish a name after an @ with, over the field it is typed in. */
export function PeopleToMention({ writing, spaceId }: { writing: Writing; spaceId: string }) {
  const people = useChats((state) => state.people);
  const members = useChats(
    (state) => state.spaces.find((space) => space.id === spaceId)?.memberIds,
  );
  const { text, start, end } = writing.written;
  const asked = start === end ? askedFor(text.slice(0, start)) : undefined;
  if (asked === undefined || !members) return null;
  const found = people
    .filter(
      (person) =>
        members.includes(person.id) &&
        !person.ownerId &&
        person.id !== me &&
        person.name.toLowerCase().includes(asked),
    )
    .slice(0, 4);
  return (
    <SuggestionRows
      items={found.map((person) => ({
        id: person.id,
        mark: <Face person={person} size="sm" presence />,
        label: person.name,
        line: person.line,
      }))}
      onPick={(id) => {
        const picked = found.find((person) => person.id === id);
        if (!picked) return;
        writing.change(({ text, start }) => {
          const before = withMention(text.slice(0, start), picked.name);
          return { text: before + text.slice(start), start: before.length, end: before.length };
        });
      }}
    />
  );
}

/** The tools for a field of Markdown, over the keyboard. What the caret is in, such as a table, brings its own. */
export function WritingBar({
  writing,
  files,
  problem,
  onRetry,
}: {
  writing: Writing;
  /** Rows that put files in the words, where they can be. */ files?: readonly ActionRow[];
  /** Why a file couldn't be put in. */ problem?: string;
  onRetry?: () => void;
}) {
  const [sheet, setSheet] = useState<"blocks" | "table" | "picture" | "ask">();
  /** What the sheet with a field asks for. It keeps its words while it slides away. */
  const [about, setAbout] = useState<"caption" | "language" | "link">("link");
  const [typed, setTyped] = useState("");
  // A picture is measured against the words it stands in.
  const width = Math.min(usePaneWidth(), readingWidth);
  const { written, change } = writing;
  const code = codeAt(written);
  const picture = code ? undefined : pictureAt(written);
  const table = code ? undefined : placeInTable(written);
  const close = () => setSheet(undefined);
  // The keyboard left for the sheet, and comes back to go on.
  const done = () => {
    close();
    afterSheet(writing.focus);
  };
  const tool = (
    label: string,
    icon: typeof Bold,
    make: (written: Written) => Written,
    active?: boolean,
  ) => <IconButton label={label} icon={icon} active={active} onPress={() => change(make)} />;
  const block = (
    label: string,
    icon: typeof Bold,
    make: (written: Written) => Written,
  ): ActionRow => ({
    label,
    icon,
    onPress: () => {
      change(make);
      afterSheet(writing.focus);
    },
  });
  const ask = (next: "caption" | "language" | "link", start: string) => {
    setTyped(start);
    setAbout(next);
    setSheet("ask");
  };
  const resize = (label: string, share: number | null): ActionRow => ({
    label,
    selected: picture && picture.width === (share && Math.round((width - 32) * share)),
    onPress: () =>
      picture &&
      change((now) =>
        setPicture(now, picture, share && Math.round((width - 32) * share), picture.caption),
      ),
  });
  return (
    <View>
      {problem ? (
        <Notice
          tone="error"
          message={problem}
          action={onRetry && { label: "Try again", onPress: onRetry }}
          className="mx-3 mb-1"
        />
      ) : null}
      <EditBar label="Format text">
        <IconButton label="Add a block" icon={Plus} onPress={() => setSheet("blocks")} />
        {table ? (
          <IconButton active label="Table" icon={Table} onPress={() => setSheet("table")} />
        ) : null}
        {picture ? (
          <IconButton active label="Picture" icon={Image} onPress={() => setSheet("picture")} />
        ) : null}
        {code ? (
          <IconButton
            active
            label={code.language ? `Code language, ${code.language}` : "Code language"}
            icon={Braces}
            onPress={() => ask("language", code.language)}
          />
        ) : null}
        {tool("Mention someone", AtSign, (now) =>
          putWords(now, !now.start || /\s/.test(now.text[now.start - 1]!) ? "@" : " @"),
        )}
        <EditBarGap />
        {tool("Heading", Heading, heading)}
        {tool("Bulleted list", List, (now) => markLines(now, "bullet"))}
        {tool("Numbered list", ListOrdered, (now) => markLines(now, "number"))}
        {tool("Checklist", ListChecks, (now) => markLines(now, "check"))}
        {tool("Quote", TextQuote, (now) => markLines(now, "quote"))}
        <EditBarGap />
        {tool("Bold", Bold, (now) => wrap(now, "**"))}
        {tool("Italic", Italic, (now) => wrap(now, "_"))}
        {tool("Strikethrough", Strikethrough, (now) => wrap(now, "~~"))}
        {tool("Code", Code, (now) => wrap(now, "`"))}
        <IconButton
          label="Link"
          icon={Link}
          active={Boolean(linkAt(written).href)}
          onPress={() => ask("link", linkAt(written).href)}
        />
      </EditBar>
      <ActionSheet
        open={sheet === "blocks"}
        onClose={close}
        label="Add a block"
        rows={[
          block("Text", Pilcrow, plain),
          block("Heading", Heading, heading),
          block("Bulleted list", List, (now) => markLines(now, "bullet")),
          block("To-do list", ListChecks, (now) => markLines(now, "check")),
          block("Numbered list", ListOrdered, (now) => markLines(now, "number")),
          block("Quote", TextQuote, (now) => markLines(now, "quote")),
          block("Code block", SquareCode, codeBlock),
          block("Table", Table, newTable),
          ...(files ?? []),
        ]}
      />
      <ActionSheet
        open={sheet === "table"}
        onClose={close}
        label="Table"
        rows={tableRows
          .filter(
            ({ change }) =>
              table !== "heading" || (change !== "row-above" && change !== "delete-row"),
          )
          .map(({ change: how, label, danger, column }) => ({
            ...block(label, danger ? Trash2 : column ? Columns2 : Rows2, (now) =>
              changeTable(now, how),
            ),
            danger,
          }))}
      />
      <ActionSheet
        open={sheet === "picture"}
        onClose={close}
        label="Picture"
        rows={[
          resize("Small", 0.25),
          resize("Medium", 0.5),
          resize("Large", 1),
          resize("Original size", null),
          {
            label: "Caption",
            onPress: () => afterSheet(() => ask("caption", picture?.caption ?? "")),
          },
        ]}
      />
      <ConfirmSheet
        open={sheet === "ask"}
        onClose={done}
        title={about === "caption" ? "Caption" : about === "language" ? "Code language" : "Link"}
        confirm="Save"
        onConfirm={() => {
          if (about === "link")
            change((now) =>
              setLink(
                now,
                writtenHref(typed)
                  .replace(/\s/g, "%20")
                  .replace(/\(/g, "%28")
                  .replace(/\)/g, "%29"),
              ),
            );
          else if (about === "language" && code)
            change((now) =>
              setLanguage(now, code.line, typed.trim().replace(/[\s`]/g, "").toLowerCase()),
            );
          else if (about === "caption" && picture)
            change((now) => setPicture(now, picture, picture.width, typed.replace(/\s+/g, " ")));
        }}
      >
        {(submit) => (
          <Field
            autoFocus
            label={
              about === "caption"
                ? "Caption (optional)"
                : about === "language"
                  ? "Language"
                  : "Address"
            }
            hint={
              about === "language"
                ? "Such as python or swift. Without one it is plain text."
                : about === "link"
                  ? "Without one, the link is taken off."
                  : undefined
            }
            value={typed}
            onChangeText={setTyped}
            autoCapitalize={about === "caption" ? "sentences" : "none"}
            autoCorrect={about === "caption"}
            keyboardType={about === "link" ? "url" : "default"}
            returnKeyType="done"
            onSubmitEditing={submit}
          />
        )}
      </ConfirmSheet>
    </View>
  );
}

const marked = /^(\s*)(?:[-*+] \[[ xX]\] |[-*+] |\d+[.)] |> ?|#{1,6} )/;

/** Takes the mark off the line the caret is in. */
function plain({ text, start }: Written): Written {
  const from = start ? text.lastIndexOf("\n", start - 1) + 1 : 0;
  const mark = marked.exec(text.slice(from));
  if (!mark) return { text, start, end: start };
  const taken = mark[0].length - mark[1]!.length;
  const caret = Math.max(from, start - taken);
  return {
    text: text.slice(0, from) + mark[1] + text.slice(from + mark[0].length),
    start: caret,
    end: caret,
  };
}
