import { LogIn } from "lucide-react";
import { Badge, Button, Field, Input, OptionSelect, Text } from "@misty-ui/desktop";
import { McpKeyValueRows } from "./McpKeyValueRows";
import type { McpAuthMode } from "./types";
import type { McpServerForm } from "./useMcpServerForm";

const headerWords = {
  title: "Custom headers (values sealed locally)",
  empty: "No custom headers added yet.",
  noun: "header",
  key: "Header name",
  keyExample: "X-API-Key",
  value: "Header value",
  valueExample: "Header value",
};

/** A remote server's address and how it is signed in to. */
export function McpRemoteFields({ form }: { form: McpServerForm }) {
  const { url, remoteProtocol, authMode, bearerToken, hasSavedBearer, clearSavedBearer, headers } =
    form.draft;
  return (
    <>
      <Field label="Server URL">
        <Input
          {...form.inputProps}
          value={url}
          placeholder="https://mcp.example.com/mcp"
          onChange={(event) => {
            form.change({ url: event.target.value });
            form.clearError();
          }}
        />
      </Field>

      <Field label="Protocol">
        <OptionSelect
          value={remoteProtocol}
          disabled={form.locked}
          options={[
            { value: "http", label: "Streamable HTTP" },
            { value: "sse", label: "Server-Sent Events (SSE)" },
          ]}
          onValueChange={(value) =>
            form.change({ remoteProtocol: value === "sse" ? "sse" : "http" })
          }
        />
      </Field>

      <Field label="Authentication">
        <OptionSelect
          value={authMode}
          disabled={form.locked}
          options={[
            { value: "none", label: "None" },
            { value: "bearer", label: "Bearer token" },
            { value: "headers", label: "Custom headers" },
            { value: "oauth", label: "OAuth sign-in" },
          ]}
          onValueChange={(value) => {
            form.change({ authMode: value as McpAuthMode });
            form.clearError();
          }}
        />
      </Field>

      {authMode === "bearer" ? (
        <div className="grid gap-2">
          {hasSavedBearer && !clearSavedBearer ? (
            <div className="flex items-center justify-between gap-2">
              <Badge tone="green">Token saved locally</Badge>
              <Button
                type="button"
                size="sm"
                variant="quiet"
                disabled={form.locked}
                onClick={() => form.change({ clearSavedBearer: true })}
              >
                Clear token
              </Button>
            </div>
          ) : null}
          <Field
            label="Bearer token"
            hint="Sealed in this computer's keychain and never synced or logged."
          >
            <Input
              {...form.inputProps}
              type="password"
              value={bearerToken}
              placeholder={
                hasSavedBearer && !clearSavedBearer
                  ? "Leave blank to keep saved token"
                  : "Paste bearer token"
              }
              onChange={(event) => {
                form.change({ bearerToken: event.target.value });
                form.clearError();
              }}
            />
          </Field>
        </div>
      ) : null}

      {authMode === "headers" ? (
        <McpKeyValueRows
          form={form}
          words={headerWords}
          rows={headers}
          onChange={(next) => form.change({ headers: next })}
        />
      ) : null}

      {authMode === "oauth" ? (
        <div className="grid gap-2">
          <Text size="meta" tone="muted" wrap>
            Sign in with your browser using OAuth 2.1. Tokens stay sealed in this computer's
            keychain.
          </Text>
          <div>
            <Button
              type="button"
              variant="secondary"
              icon={LogIn}
              disabled={form.busy || !url.trim().startsWith("https://")}
              onClick={() => void form.handleOAuthSignIn()}
            >
              Sign in with OAuth
            </Button>
          </div>
        </div>
      ) : null}
    </>
  );
}
