import { findStringMatches, type TextSearchOptions } from "@misty/work/search/textMatches";
import {
  BottomSheet,
  Button,
  ChatRow,
  EmptyState,
  Notice,
  PropertyChip,
  SearchField,
} from "@misty-ui/mobile";
import { useMemo, useState } from "react";
import { View } from "react-native";
import { shortTime } from "./time";

/** Something that was said, as it is searched. */
export type FindEntry = { key: string; id: string; name: string; text: string; at?: number };

const around = 40;
const most = 200;
const toggles: [keyof TextSearchOptions, string][] = [
  ["caseSensitive", "Match case"],
  ["wholeWord", "Whole word"],
  ["regexp", "Pattern"],
];

function badPattern(text: string) {
  try {
    new RegExp(text);
    return false;
  } catch {
    return true;
  }
}

/** Finds words in what was said, newest first, and goes there. */
export function FindSheet({
  open,
  title,
  label,
  entries,
  older,
  onClose,
  onPick,
}: {
  open: boolean;
  title: string;
  /** What is searched, inside its field. */
  label: string;
  entries: readonly FindEntry[];
  /** Given while what was said before isn't here yet. */
  older?: { loading: boolean; onLoad: () => void };
  onClose: () => void;
  onPick: (id: string) => void;
}) {
  const [query, setQuery] = useState("");
  const [options, setOptions] = useState<TextSearchOptions>({});
  const asked = query.trim();
  const found = useMemo(() => {
    if (!asked || !open) return [];
    const rows: (FindEntry & { line: string })[] = [];
    for (const entry of entries) {
      // On one line, as it is shown.
      const flat = entry.text.replace(/\s+/g, " ");
      const [first] = findStringMatches(flat, asked, options);
      if (!first) continue;
      const from = Math.max(0, first.start - around);
      rows.push({
        ...entry,
        line: `${from ? "…" : ""}${flat.slice(from, first.end + around * 2)}`,
      });
      if (rows.length === most) break;
    }
    return rows;
  }, [asked, entries, open, options]);
  const wrong = Boolean(options.regexp && asked && badPattern(asked));
  return (
    <BottomSheet full open={open} onClose={onClose} title={title}>
      <SearchField
        autoFocus
        label={label}
        value={query}
        onChangeText={setQuery}
        className="mx-3 mb-2"
      />
      <View className="flex-row flex-wrap gap-2 px-3 pb-2">
        {toggles.map(([key, name]) => (
          <PropertyChip
            key={key}
            label={name}
            value={name}
            selected={Boolean(options[key])}
            onPress={() => setOptions((now) => ({ ...now, [key]: !now[key] }))}
          />
        ))}
      </View>
      {wrong ? (
        <Notice tone="error" className="mx-3 mb-2" message="That pattern isn’t finished." />
      ) : null}
      {found.map(({ key, id, name, line, at }) => (
        <ChatRow
          key={key}
          face={null}
          name={name}
          line={line}
          when={at ? shortTime(at) : undefined}
          onPress={() => {
            onClose();
            onPick(id);
          }}
        />
      ))}
      {asked && !wrong && !found.length ? (
        <EmptyState title={`Nothing matches “${asked}”`} />
      ) : null}
      {asked && !wrong && older ? (
        <Button
          size="lg"
          label="Search older messages"
          busy={older.loading}
          className="mx-3 mt-2"
          onPress={older.onLoad}
        />
      ) : null}
    </BottomSheet>
  );
}
