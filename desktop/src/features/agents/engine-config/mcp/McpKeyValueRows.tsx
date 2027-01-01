import { Plus, X } from "lucide-react";
import { Button, IconButton, Input, Text } from "@misty-ui/desktop";
import { newKvRow, type KvDraftRow } from "./mcpServerDraft";
import type { McpServerForm } from "./useMcpServerForm";

/** Named secrets of a server, its headers or environment variables, one to a row. */
export function McpKeyValueRows({
  form,
  words,
  rows,
  onChange,
}: {
  form: McpServerForm;
  words: {
    title: string;
    empty: string;
    noun: string;
    key: string;
    keyExample: string;
    value: string;
    valueExample: string;
  };
  rows: KvDraftRow[];
  onChange: (rows: KvDraftRow[]) => void;
}) {
  const edit = (id: string, patch: Partial<KvDraftRow>) =>
    onChange(rows.map((item) => (item.id === id ? { ...item, ...patch } : item)));
  return (
    <div className="grid gap-2">
      <div className="flex items-center justify-between gap-2">
        <Text size="meta" tone="muted">
          {words.title}
        </Text>
        <Button
          type="button"
          size="sm"
          variant="secondary"
          icon={Plus}
          disabled={form.locked}
          onClick={() => onChange([...rows, newKvRow()])}
        >
          Add {words.noun}
        </Button>
      </div>
      {rows.length === 0 ? (
        <Text size="meta" tone="muted" wrap>
          {words.empty}
        </Text>
      ) : (
        <div className="grid gap-2">
          {rows.map((row) => (
            <div key={row.id} className="flex items-center gap-2">
              <Input
                {...form.inputProps}
                aria-label={words.key}
                value={row.key}
                placeholder={words.keyExample}
                onChange={(event) => edit(row.id, { key: event.target.value })}
              />
              <Input
                {...form.inputProps}
                type="password"
                aria-label={words.value}
                value={row.value}
                placeholder={row.savedHidden ? "Saved — leave blank to keep" : words.valueExample}
                onChange={(event) => edit(row.id, { value: event.target.value })}
              />
              <IconButton
                label={`Remove ${words.noun}`}
                size="sm"
                disabled={form.locked}
                onClick={() => onChange(rows.filter((item) => item.id !== row.id))}
              >
                <X />
              </IconButton>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
