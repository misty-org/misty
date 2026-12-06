import { personalAgentsAPI } from "./personal_agents_api";
import { AgentEngineRows } from "@/features/agents/engines/AgentEngineRows";
import type { AgentProfile, AgentProfileInput } from "@/shared/schemas";
import {
  Button,
  Field,
  Input,
  RowGroupStack,
  SettingsSection,
  Textarea,
  useConfirmDelete,
  useNotice,
} from "@misty/ui";
import { useEffect, useState } from "react";
import { AgentFacePicker } from "./AgentFacePicker";
import { AgentSpaceRow, useAgentHomeSpace } from "./AgentSpaceField";
import { AgentWakeRow } from "./AgentWakeRow";
import { useUserStore } from "@/features/account/core";
import { AgentKitRows } from "@/features/agents/kit/AgentKitRows";
import { kitOf } from "@/features/agents/kit/agent_kit";

const emptyProfile: AgentProfileInput = {
  name: "",
  role: "",
  description: "",
  instructions: "",
  icon: "",
  avatar: {},
  reasoning_effort: "",
  enabled: true,
};

function draftOf(profile: AgentProfileInput): AgentProfileInput {
  return {
    name: profile.name,
    role: profile.role,
    description: profile.description,
    instructions: profile.instructions,
    icon: profile.icon,
    avatar: profile.avatar,
    reasoning_effort: profile.reasoning_effort,
    enabled: profile.enabled,
    engine: profile.engine,
    origin: profile.origin,
    skills: profile.skills ?? [],
    plugins: profile.plugins ?? [],
    mcp_servers: profile.mcp_servers ?? [],
    connectors: profile.connectors ?? [],
  };
}

export function AgentEditor({
  profile,
  onSaved,
  onRemoved,
  onStatusChange,
}: {
  profile?: AgentProfile;
  onSaved(id: string): Promise<void>;
  onRemoved(): Promise<void>;
  onStatusChange(status: { dirty: boolean; busy: boolean }): void;
}) {
  const [baseline, setBaseline] = useState(() => draftOf(profile ?? emptyProfile));
  const [draft, setDraft] = useState(baseline);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const { confirm, dialog } = useConfirmDelete();
  const home = useAgentHomeSpace(profile);
  const readOnly = profile?.can_edit === false;
  const me = useUserStore((state) => state.me?.id ?? "");
  const wakes = Boolean(profile?.project_id && profile.space_id && profile.revision && me && profile.owner_user_id === me);
  const managed = Boolean(profile?.system_managed);
  const sharedSpace = home?.space && !home.personal ? home.space.name : "";
  const dirty = JSON.stringify(draft) !== JSON.stringify(baseline);
  const showSave = !profile || dirty;
  const canDelete = Boolean(profile && !managed && !readOnly);
  useEffect(() => {
    onStatusChange({ dirty, busy });
    return () => onStatusChange({ dirty: false, busy: false });
  }, [dirty, busy, onStatusChange]);
  useNotice(Boolean(error), { message: error, tone: "error", onDismiss: () => setError("") });
  const update = <K extends keyof AgentProfileInput>(key: K, value: AgentProfileInput[K]) =>
    setDraft((current) => ({ ...current, [key]: value }));
  async function save() {
    setBusy(true);
    setError("");
    try {
      const saved = await personalAgentsAPI.save(
        { ...draft, version: profile?.version },
        profile?.id,
      );
      await onSaved(saved.id);
      setBaseline(draft);
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }
  const remove = () =>
    void confirm({
      title: `Delete ${profile?.name}?`,
      what: sharedSpace
        ? `It leaves ${sharedSpace} for everyone there and its work stops. Its chats are kept.`
        : "Its work stops. Its chats are kept.",
      onConfirm: async () => {
        await personalAgentsAPI.remove(profile!.id);
        await onRemoved();
      },
    });
  return (
    <form
      className="grid gap-6 p-1"
      onSubmit={(event) => {
        event.preventDefault();
        void save();
      }}
    >
      <fieldset disabled={readOnly} className="contents">
        <AgentFacePicker
          profile={profile}
          name={draft.name}
          avatar={draft.avatar}
          disabled={busy || readOnly}
          onChange={(avatar) => update("avatar", avatar)}
        />
        <Field label="Name">
          <Input
            required
            maxLength={80}
            value={draft.name}
            readOnly={managed || readOnly}
            onChange={(event) => update("name", event.target.value)}
          />
        </Field>
        <Field label="Instructions">
          <Textarea
            className="min-h-32 resize-y"
            rows={10}
            maxLength={100000}
            placeholder="How this agent works, and what it should know about you"
            value={draft.instructions}
            readOnly={readOnly}
            onChange={(event) => update("instructions", event.target.value)}
          />
        </Field>
        <RowGroupStack>
          <SettingsSection title="Engine">
            <AgentEngineRows
              engine={draft.engine ?? ""}
              locked={managed || readOnly}
              onEngine={(engine) => update("engine", engine)}
            />
          </SettingsSection>
          {managed ? null : (
            <SettingsSection title="Kit">
              <AgentKitRows
                engine={draft.engine ?? ""}
                kit={kitOf(draft)}
                locked={busy || readOnly}
                onChange={(kit) => setDraft((current) => ({ ...current, ...kit }))}
              />
            </SettingsSection>
          )}
          {profile ? (
            <SettingsSection title="Space">
              <AgentSpaceRow agent={profile} />
            </SettingsSection>
          ) : null}
          {profile && wakes ? (
            <SettingsSection title="Inbox">
              <AgentWakeRow agent={profile} />
            </SettingsSection>
          ) : null}
        </RowGroupStack>
      </fieldset>
      {showSave || canDelete ? (
        <div className="flex items-center gap-3">
          {showSave ? (
            <Button variant="primary" disabled={!draft.name.trim() || busy} type="submit">
              {profile ? "Save changes" : "Create agent"}
            </Button>
          ) : null}
          <div className="flex-1" />
          {canDelete ? (
            <Button type="button" variant="danger" disabled={busy} onClick={remove}>
              Delete agent
            </Button>
          ) : null}
        </div>
      ) : null}
      {dialog}
    </form>
  );
}
