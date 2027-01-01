import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  OptionSelect,
  Switch,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { errorText } from "@shared/lib/format";
import { stageTeamMcpServerLocally } from "@features/settings/extensions/teamExtensions";
import type {
  SpaceTeamMcpServer,
  SpaceTeamMcpServerInput,
  TeamMcpTransport,
} from "@features/spaces/team-environment";

const TRANSPORT_OPTIONS = [
  { value: "stdio", label: "Local command (stdio)" },
  { value: "http", label: "Remote HTTPS (Streamable HTTP)" },
  { value: "sse", label: "Remote HTTPS (SSE)" },
];

function parseLines(raw: string): string[] {
  return raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
}

function parseCommaOrLines(raw: string): string[] {
  return raw
    .split(/[\r\n,]+/)
    .map((item) => item.trim())
    .filter(Boolean);
}

export function TeamMcpServerDialog({
  open,
  onOpenChange,
  initial,
  onSubmit,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  initial: SpaceTeamMcpServer | null;
  onSubmit: (input: SpaceTeamMcpServerInput, existingId?: string) => Promise<void>;
}) {
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [transport, setTransport] = useState<TeamMcpTransport>("stdio");
  const [command, setCommand] = useState("");
  const [argsText, setArgsText] = useState("");
  const [url, setUrl] = useState("");
  const [envKeysText, setEnvKeysText] = useState("");
  const [headerKeysText, setHeaderKeysText] = useState("");
  const [disabledToolsText, setDisabledToolsText] = useState("");
  const [enabled, setEnabled] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
    setName(initial?.name ?? "");
    setDescription(initial?.description ?? "");
    setTransport(initial?.transport ?? "stdio");
    setCommand(initial?.command ?? "");
    setArgsText((initial?.args ?? []).join("\n"));
    setUrl(initial?.url ?? "");
    setEnvKeysText((initial?.env_keys ?? []).join(", "));
    setHeaderKeysText((initial?.headers_keys ?? []).join(", "));
    setDisabledToolsText((initial?.disabled_tools ?? []).join(", "));
    setEnabled(initial?.enabled ?? true);
    setError("");
    setSaving(false);
  }, [open, initial]);

  const handleSave = async () => {
    if (saving) return;
    if (!name.trim()) {
      setError("Enter a server name.");
      return;
    }
    const envKeys = parseCommaOrLines(envKeysText);
    const headerKeys = parseCommaOrLines(headerKeysText);
    if (envKeys.some((k) => k.includes("=") || k.includes(":"))) {
      setError("Enter environment variable names only (such as LINEAR_API_KEY), never values.");
      return;
    }
    if (headerKeys.some((k) => k.includes("=") || k.includes(":"))) {
      setError("Enter header names only (such as Authorization), never secret token values.");
      return;
    }
    if (transport === "stdio" && !command.trim()) {
      setError("Enter the executable command for this stdio MCP server.");
      return;
    }
    if (transport !== "stdio" && !url.trim().toLowerCase().startsWith("https://")) {
      setError("Remote Team MCP servers must use an https:// URL.");
      return;
    }

    setSaving(true);
    setError("");
    try {
      await onSubmit(
        {
          name: name.trim(),
          description: description.trim(),
          transport,
          command: transport === "stdio" ? command.trim() : "",
          args: transport === "stdio" ? parseLines(argsText) : [],
          url: transport !== "stdio" ? url.trim() : "",
          env_keys: envKeys,
          headers_keys: headerKeys,
          disabled_tools: parseCommaOrLines(disabledToolsText),
          enabled,
        },
        initial?.id,
      );
      onOpenChange(false);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !saving && onOpenChange(next)}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>{initial ? "Edit team MCP server" : "Add team MCP server"}</DialogTitle>
          <DialogDescription>
            Syncs non-secret server metadata only. Each member sets their own API keys, bearer
            tokens, or OAuth sign-ins locally on their computer.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-4">
            <Field label="Server name">
              <Input
                aria-label="Server name"
                placeholder="linear"
                maxLength={128}
                disabled={saving}
                value={name}
                onChange={(event) => {
                  setName(event.target.value);
                  if (error) setError("");
                }}
              />
            </Field>
            <Field label="Description">
              <Input
                aria-label="Server description"
                placeholder="Shared team issue tracker tools"
                maxLength={1000}
                disabled={saving}
                value={description}
                onChange={(event) => setDescription(event.target.value)}
              />
            </Field>
            <Field label="Transport">
              <OptionSelect
                aria-label="Transport"
                value={transport}
                options={TRANSPORT_OPTIONS}
                disabled={saving}
                onValueChange={(next) => {
                  setTransport(next as TeamMcpTransport);
                  setError("");
                }}
              />
            </Field>

            {transport === "stdio" ? (
              <>
                <Field
                  label="Command"
                  hint="Fixed executable name (for example npx or uvx). Inline shell wrappers are rejected."
                >
                  <Input
                    aria-label="Command"
                    placeholder="npx"
                    maxLength={512}
                    disabled={saving}
                    value={command}
                    onChange={(event) => setCommand(event.target.value)}
                  />
                </Field>
                <Field
                  label="Arguments"
                  hint="One argument per line. Never include tokens or passwords."
                >
                  <Textarea
                    aria-label="Arguments"
                    className="w-full"
                    rows={3}
                    disabled={saving}
                    placeholder={"-y\n@modelcontextprotocol/server-github"}
                    value={argsText}
                    onChange={(event) => setArgsText(event.target.value)}
                  />
                </Field>
              </>
            ) : (
              <Field
                label="Remote HTTPS URL"
                hint="Must start with https:// and point to a public host. Never embed credentials in the URL."
              >
                <Input
                  aria-label="Remote HTTPS URL"
                  placeholder="https://mcp.example.com/v1"
                  maxLength={2048}
                  disabled={saving}
                  value={url}
                  onChange={(event) => setUrl(event.target.value)}
                />
              </Field>
            )}

            <Field
              label="Required environment variable names"
              hint="Variable names only, comma or newline separated. Members enter their own values locally."
            >
              <Input
                aria-label="Required environment variable names"
                placeholder="GITHUB_TOKEN, LINEAR_API_KEY"
                disabled={saving}
                value={envKeysText}
                onChange={(event) => setEnvKeysText(event.target.value)}
              />
            </Field>

            {transport !== "stdio" ? (
              <Field
                label="Required HTTP header names"
                hint="Header names only, comma or newline separated. Never paste header values here."
              >
                <Input
                  aria-label="Required HTTP header names"
                  placeholder="Authorization, X-Workspace-Id"
                  disabled={saving}
                  value={headerKeysText}
                  onChange={(event) => setHeaderKeysText(event.target.value)}
                />
              </Field>
            ) : null}

            <Field
              label="Recommended disabled tools"
              hint="Optional tool names turned off by default when members stage this server."
            >
              <Input
                aria-label="Recommended disabled tools"
                placeholder="delete_issue, force_push"
                disabled={saving}
                value={disabledToolsText}
                onChange={(event) => setDisabledToolsText(event.target.value)}
              />
            </Field>

            <div className="flex items-center justify-between gap-2">
              <Text size="control">Enabled for Space members</Text>
              <Switch
                aria-label="Enabled for Space members"
                checked={enabled}
                disabled={saving}
                onCheckedChange={(checked) => setEnabled(checked === true)}
              />
            </div>

            {error ? <FieldError message={error} /> : null}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button size="md" variant="quiet" disabled={saving} onClick={() => onOpenChange(false)}>
            Cancel
          </Button>
          <Button size="md" variant="primary" disabled={saving} onClick={() => void handleSave()}>
            {initial ? "Save" : "Add"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/**
 * Local-only credential dialog: seals a member's own env values, headers, or bearer token
 * into this computer's encrypted Misty vault via `mcpAPI.save`. Never touches the server.
 */
export function LocalMcpKeyDialog({
  server,
  onClose,
  onConfigured,
}: {
  server: SpaceTeamMcpServer | null;
  onClose: () => void;
  onConfigured: () => void;
}) {
  const [envValues, setEnvValues] = useState<Record<string, string>>({});
  const [headerValues, setHeaderValues] = useState<Record<string, string>>({});
  const [bearerToken, setBearerToken] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!server) return;
    setEnvValues({});
    setHeaderValues({});
    setBearerToken("");
    setError("");
    setSaving(false);
  }, [server]);

  const handleSave = async () => {
    if (!server || saving) return;
    setSaving(true);
    setError("");
    try {
      await stageTeamMcpServerLocally(server, {
        envValues,
        headerValues,
        bearerToken: bearerToken.trim() || undefined,
      });
      notify({ message: `Saved local credentials for "${server.name}" on this computer.` });
      onConfigured();
      onClose();
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setSaving(false);
    }
  };

  return (
    <Dialog open={server !== null} onOpenChange={(next) => !next && !saving && onClose()}>
      <DialogContent size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>
            {server ? `Configure local keys for ${server.name}` : "Configure local keys"}
          </DialogTitle>
          <DialogDescription>
            Values entered here are sealed in this computer's keychain vault and never synced to
            your Space or other devices. Leave any field blank to keep an existing saved value.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          {server ? (
            <div className="flex flex-col gap-4">
              {server.transport !== "stdio" ? (
                <Field
                  label="Bearer token (optional)"
                  hint="Stored locally only for remote HTTPS authentication."
                >
                  <Input
                    aria-label="Bearer token"
                    type="password"
                    autoComplete="off"
                    placeholder="Paste personal token"
                    disabled={saving}
                    value={bearerToken}
                    onChange={(event) => setBearerToken(event.target.value)}
                  />
                </Field>
              ) : null}

              {server.env_keys.map((key) => (
                <Field key={`env:${key}`} label={key} hint="Environment variable (local only)">
                  <Input
                    aria-label={key}
                    type="password"
                    autoComplete="off"
                    placeholder="Leave blank to keep existing"
                    disabled={saving}
                    value={envValues[key] ?? ""}
                    onChange={(event) =>
                      setEnvValues((prev) => ({ ...prev, [key]: event.target.value }))
                    }
                  />
                </Field>
              ))}

              {server.headers_keys.map((key) => (
                <Field key={`hdr:${key}`} label={key} hint="HTTP header value (local only)">
                  <Input
                    aria-label={key}
                    type="password"
                    autoComplete="off"
                    placeholder="Leave blank to keep existing"
                    disabled={saving}
                    value={headerValues[key] ?? ""}
                    onChange={(event) =>
                      setHeaderValues((prev) => ({ ...prev, [key]: event.target.value }))
                    }
                  />
                </Field>
              ))}

              {server.env_keys.length === 0 &&
              server.headers_keys.length === 0 &&
              server.transport === "stdio" ? (
                <Text size="meta" tone="muted" wrap>
                  This stdio MCP server declares no required environment variables.
                </Text>
              ) : null}

              {error ? <FieldError message={error} /> : null}
            </div>
          ) : null}
        </DialogBody>
        <DialogFooter>
          <Button size="md" variant="quiet" disabled={saving} onClick={onClose}>
            Cancel
          </Button>
          <Button size="md" variant="primary" disabled={saving} onClick={() => void handleSave()}>
            Save locally
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
