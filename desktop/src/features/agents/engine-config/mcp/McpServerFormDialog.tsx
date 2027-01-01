import { useState } from "react";
import {
  AgentLogo,
  Button,
  ChoiceGroup,
  ConfirmDeleteDialog,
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
  PaneLoading,
  SettingsRow,
  SettingsSection,
  Switch,
  Text,
} from "@misty-ui/desktop";
import { ENGINE_NAMES, OFFERED_ENGINES } from "@features/agents/engine-config/channels";
import type { TransportGroup } from "./mcpServerDraft";
import { McpConfigTools } from "./McpConfigTools";
import { McpRemoteFields } from "./McpRemoteFields";
import { McpStdioFields } from "./McpStdioFields";
import { useMcpServerForm, type McpServerFormOptions } from "./useMcpServerForm";

export function McpServerFormDialog(props: McpServerFormOptions) {
  const { editEntryId, onClose, onDelete } = props;
  const editing = Boolean(editEntryId);
  const form = useMcpServerForm(props);
  const { draft, busy, locked, saving, readonlyReason } = form;
  const [confirmRemoveOpen, setConfirmRemoveOpen] = useState(false);

  const toggleEngine = (engineId: string, on: boolean) => {
    form.clearError();
    const others = draft.selectedEngines.filter((id) => id !== engineId);
    form.change({ selectedEngines: on ? [...others, engineId] : others });
  };

  return (
    <>
      <Dialog
        open
        onOpenChange={(open) => {
          if (!open && !saving) onClose();
        }}
      >
        <DialogContent size="md" layout="scroll">
          <DialogHeader>
            <DialogTitle>{editing ? "Edit MCP server" : "Add MCP server"}</DialogTitle>
            <DialogDescription>
              {editing
                ? "Update this server's connection settings. Saved credentials stay sealed locally."
                : "Connect a remote HTTP/SSE endpoint or launch a local stdio command."}
            </DialogDescription>
          </DialogHeader>
          <DialogBody className="grid min-w-0 gap-4">
            {form.loading ? (
              <PaneLoading inline label="MCP server settings" />
            ) : form.loadError ? (
              <FieldError message={form.loadError} />
            ) : (
              <>
                {readonlyReason ? (
                  <Text size="meta" tone="muted" wrap>
                    {readonlyReason}
                  </Text>
                ) : null}

                <div className="grid gap-1.5">
                  <Text size="control">Transport</Text>
                  <ChoiceGroup<TransportGroup>
                    label="MCP server transport"
                    value={draft.transportGroup}
                    disabled={locked}
                    options={[
                      { value: "remote", label: "Remote (HTTP / SSE)" },
                      { value: "stdio", label: "Local (stdio)" },
                    ]}
                    onChange={(next) => {
                      form.change({ transportGroup: next });
                      form.clearError();
                    }}
                  />
                </div>

                <McpConfigTools form={form} />

                <Field label="Server name">
                  <Input
                    {...form.inputProps}
                    value={draft.name}
                    placeholder="linear-mcp"
                    onChange={(event) => {
                      form.change({ name: event.target.value });
                      form.clearError();
                    }}
                  />
                </Field>

                {draft.transportGroup === "remote" ? (
                  <McpRemoteFields form={form} />
                ) : (
                  <McpStdioFields form={form} />
                )}

                {!form.isCliOrigin ? (
                  <SettingsSection
                    title="Target engines"
                    description="Choose which engines receive this server when Misty starts a run."
                  >
                    {OFFERED_ENGINES.map((engine) => (
                      <SettingsRow
                        key={engine}
                        leading={<AgentLogo agent={engine} />}
                        label={ENGINE_NAMES[engine]}
                        compact
                      >
                        <Switch
                          aria-label={`Enable for ${ENGINE_NAMES[engine]}`}
                          checked={draft.selectedEngines.includes(engine)}
                          disabled={busy}
                          onCheckedChange={(checked) => toggleEngine(engine, checked)}
                        />
                      </SettingsRow>
                    ))}
                  </SettingsSection>
                ) : null}

                <FieldError message={form.submitError} />
              </>
            )}
          </DialogBody>
          <DialogFooter
            start={
              editing && onDelete && !readonlyReason ? (
                <Button
                  type="button"
                  variant="danger"
                  disabled={busy}
                  onClick={() => setConfirmRemoveOpen(true)}
                >
                  Remove
                </Button>
              ) : null
            }
          >
            <Button type="button" variant="quiet" disabled={saving} onClick={onClose}>
              Cancel
            </Button>
            <Button
              type="button"
              variant="primary"
              disabled={locked || Boolean(form.loadError)}
              onClick={() => void form.handleSubmit()}
            >
              {editing ? "Save" : "Add"}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      <ConfirmDeleteDialog
        open={confirmRemoveOpen}
        onOpenChange={setConfirmRemoveOpen}
        title={`Remove "${form.savedName}"?`}
        what="This removes the MCP server configuration, its sealed local credentials, and its tool settings from this computer."
        confirmLabel="Remove"
        onConfirm={form.handleDeleteConfirm}
      />
    </>
  );
}
