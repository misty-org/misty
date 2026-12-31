import { Plus, X } from "lucide-react";
import { Button, Field, IconButton, Input, Text } from "@misty-ui/desktop";
import { newArgRow } from "./mcpServerDraft";
import { McpKeyValueRows } from "./McpKeyValueRows";
import type { McpServerForm } from "./useMcpServerForm";

const variableWords = {
  title: "Environment variables (values sealed locally)",
  empty: "No environment variables set.",
  noun: "variable",
  key: "Variable name",
  keyExample: "API_KEY",
  value: "Variable value",
  valueExample: "Value",
};

/** The command a local server is started with. */
export function McpStdioFields({ form }: { form: McpServerForm }) {
  const { command, args, envRows } = form.draft;
  return (
    <>
      <Field label="Command" hint="Executable launched directly without a shell.">
        <Input
          {...form.inputProps}
          value={command}
          placeholder="npx"
          onChange={(event) => {
            form.change({ command: event.target.value });
            form.clearError();
          }}
        />
      </Field>

      <div className="grid gap-2">
        <div className="flex items-center justify-between gap-2">
          <Text size="meta" tone="muted">
            Arguments (passed as a fixed list)
          </Text>
          <Button
            type="button"
            size="sm"
            variant="secondary"
            icon={Plus}
            disabled={form.locked}
            onClick={() => form.change({ args: [...args, newArgRow()] })}
          >
            Add argument
          </Button>
        </div>
        {args.length === 0 ? (
          <Text size="meta" tone="muted" wrap>
            No arguments. Add each flag or package name as its own row.
          </Text>
        ) : (
          <div className="grid gap-2">
            {args.map((row, index) => (
              <div key={row.id} className="flex items-center gap-2">
                <Input
                  {...form.inputProps}
                  aria-label={`Argument ${index + 1}`}
                  value={row.value}
                  placeholder={index === 0 ? "-y" : "@modelcontextprotocol/server"}
                  onChange={(event) =>
                    form.change({
                      args: args.map((item) =>
                        item.id === row.id ? { ...item, value: event.target.value } : item,
                      ),
                    })
                  }
                />
                <IconButton
                  label="Remove argument"
                  size="sm"
                  disabled={form.locked}
                  onClick={() => form.change({ args: args.filter((item) => item.id !== row.id) })}
                >
                  <X />
                </IconButton>
              </div>
            ))}
          </div>
        )}
      </div>

      <McpKeyValueRows
        form={form}
        words={variableWords}
        rows={envRows}
        onChange={(next) => form.change({ envRows: next })}
      />
    </>
  );
}
