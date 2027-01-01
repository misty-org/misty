import { useState } from "react";
import { CheckCircle2, FileJson } from "lucide-react";
import { Button, Text, Textarea } from "@misty-ui/desktop";
import type { McpServerForm } from "./useMcpServerForm";

/** Fills the form from a pasted JSON config, and checks it before it is saved. */
export function McpConfigTools({ form }: { form: McpServerForm }) {
  const [jsonOpen, setJsonOpen] = useState(false);
  const [jsonPaste, setJsonPaste] = useState("");
  return (
    <>
      <div className="flex items-center justify-between gap-2">
        <Button
          type="button"
          size="sm"
          variant="quiet"
          icon={FileJson}
          disabled={form.locked}
          onClick={() => setJsonOpen((v) => !v)}
        >
          {jsonOpen ? "Hide JSON paste" : "Paste JSON config…"}
        </Button>
        <Button
          type="button"
          size="sm"
          variant="secondary"
          icon={CheckCircle2}
          disabled={form.busy || form.checking}
          onClick={() => void form.checkBeforeSaving()}
        >
          Check config
        </Button>
      </div>

      {form.checkStatus ? (
        <Text size="caption" tone={form.checkStatus.ok ? "muted" : "danger"} wrap>
          {form.checkStatus.message}
        </Text>
      ) : null}

      {jsonOpen ? (
        <div className="flex flex-col gap-2 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover/40 p-2.5">
          <Textarea
            variant="code"
            rows={4}
            placeholder='{"mcpServers":{"my-mcp":{"url":"https://mcp.example.com/mcp"}}}'
            value={jsonPaste}
            onChange={(e) => setJsonPaste(e.target.value)}
          />
          <div className="flex justify-end">
            <Button
              type="button"
              size="sm"
              variant="secondary"
              disabled={!jsonPaste.trim()}
              onClick={() => {
                if (!form.applyJson(jsonPaste)) return;
                setJsonOpen(false);
                setJsonPaste("");
              }}
            >
              Apply JSON
            </Button>
          </div>
        </div>
      ) : null}
    </>
  );
}
