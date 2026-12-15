import { useEffect, useMemo, useState, type FormEvent } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  OptionSelect,
  spaceIcons,
  type ChoiceGroupOption,
} from "@misty/ui";
import { spacesAPI } from "@/features/spaces/api/api";
import { channelAudience } from "@/features/spaces/api/channel_audience";
import { SystemErrorNotice } from "@/shared/platform/system_errors";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import {
  mistyEngine,
  openAgentsHub,
  removeAgent,
  saveAgent,
  spaceAgentsAPI,
  useEnginesList,
  type SpaceAgent,
} from "@/features/agents";
import { useSpaceRoles, useSpaceCan } from "@/features/spaces/roles/use_space_roles";
import { useAuth } from "@/features/account";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { loadSpaceMembers } from "@/features/spaces/chat/load_space_members";
import { useBlockedIds } from "@/features/spaces/members/blocks";
import { channelLayout, channelsIn } from "./channel_layout";
import { useSpaceConversations } from "./use_space_conversations";
import { useChannelCreation } from "./NewChannelButton";
import { ChannelAccessRows } from "./ChannelAccessRows";
import { ChannelAgentField } from "./ChannelAgentField";
import { ChannelEngineField } from "./ChannelEngineField";
import { DirectPersonField } from "./DirectPersonField";
import { ChannelHostingSection } from "@/features/agents";
import {
  accessChanged,
  applyRoleAccess,
  readAllowedRoles,
  type RoleAccess,
} from "./channel_role_access";

type Kind = "text" | "voice" | "agent";
type Mode = "group" | "direct" | "multi" | "single" | "voice";

const kindOptions: ChoiceGroupOption<Kind>[] = [
  { value: "text", label: "Text", icon: spaceIcons.channel },
  { value: "voice", label: "Voice", icon: spaceIcons.voice },
  { value: "agent", label: "Agent", icon: spaceIcons.agents },
];

const modeOptions: Record<Kind, ChoiceGroupOption<Mode>[]> = {
  text: [
    { value: "group", label: "Group" },
    { value: "direct", label: "Direct" },
  ],
  voice: [{ value: "voice", label: "Voice" }],
  agent: [
    { value: "multi", label: "Multi" },
    { value: "single", label: "Single" },
  ],
};

function allowedModes(can: { manage: boolean; single: boolean; direct: boolean }): Mode[] {
  return [
    ...(can.manage ? (["group", "voice", "multi"] as const) : []),
    ...(can.direct ? (["direct"] as const) : []),
    ...(can.single ? (["single"] as const) : []),
  ];
}

const kindOf = (mode: Mode): Kind =>
  mode === "voice" ? "voice" : mode === "multi" || mode === "single" ? "agent" : "text";

const errorText = (reason: unknown) =>
  reason instanceof Error ? reason.message : "The channel could not be saved.";

export function CreateEditConversationDialog({
  spaceId,
  open,
  onOpenChange,
  conversation,
  categoryId: startCategory = null,
  onSaved,
}: {
  spaceId: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  conversation?: SpaceConversation | null;
  categoryId?: string | null;
  onSaved: (conversation: SpaceConversation) => void;
}) {
  const { manage: canManage, single: canSingle, direct: canDirect } = useChannelCreation(spaceId);
  const personal = useSpacesStore(
    (state) => state.spaces.find((space) => space.id === spaceId)?.is_personal,
  );
  const modes = useMemo(
    () =>
      allowedModes({ manage: canManage, single: canSingle, direct: canDirect }).filter(
        (mode) => !personal || mode !== "multi",
      ),
    [canManage, canSingle, canDirect, personal],
  );
  const canMakeAgents = useSpaceCan(spaceId, "agents.make");
  const [title, setTitle] = useState("");
  const [mode, setMode] = useState<Mode>("group");
  const [engine, setEngine] = useState("");
  const [agentId, setAgentId] = useState("");
  const [making, setMaking] = useState(false);
  const [agents, setAgents] = useState<SpaceAgent[] | undefined>(undefined);
  const [peer, setPeer] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [nameError, setNameError] = useState("");
  const [pickError, setPickError] = useState("");
  const { data: engineList, loading: enginesLoading } = useEnginesList();
  const engines = useMemo(
    () =>
      engineList
        ? engineList
            .filter((item) => item.id !== mistyEngine)
            .sort((a, b) => Number(b.installed) - Number(a.installed))
        : enginesLoading
          ? null
          : [],
    [engineList, enginesLoading],
  );
  const roles = useSpaceRoles(spaceId);
  const defaultRole = useMemo(() => roles?.find((role) => role.is_default), [roles]);
  const defaultRoleId = defaultRole?.id ?? "";
  const customRoles = useMemo(() => (roles ?? []).filter((role) => !role.is_default), [roles]);
  const { user } = useAuth();
  const [access, setAccess] = useState<RoleAccess>({ everyone: true, roleIds: [] });
  const { conversations, categories } = useSpaceConversations(spaceId);
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  const blocked = useBlockedIds();
  const [category, setCategory] = useState("");
  const kind = kindOf(mode);
  const editing = Boolean(conversation);
  const shared = conversation
    ? channelAudience(conversation) === "space"
    : mode === "group" || mode === "multi" || mode === "voice";
  const agentChoice = !editing && (mode === "multi" || mode === "single");

  useEffect(() => {
    if (!open) return;
    setError("");
    setNameError("");
    setPickError("");
    setTitle(conversation?.title ?? "");
    setEngine("");
    setAgentId("");
    setMaking(false);
    setPeer("");
    setCategory((conversation ? conversation.category_id : startCategory) ?? "");
  }, [open, conversation, startCategory]);

  useEffect(() => {
    if (open) setAccess(readAllowedRoles(conversation, defaultRoleId, customRoles));
  }, [open, conversation, defaultRoleId, customRoles]);

  useEffect(() => {
    if (!modes.includes(mode) && modes[0]) setMode(modes[0]);
  }, [modes, mode]);

  useEffect(() => {
    if (!open || !agentChoice) return;
    let live = true;
    void spaceAgentsAPI
      .list(spaceId)
      .then((listed) => {
        if (!live) return;
        setAgents(listed.agents);
        if (!listed.agents.length && canMakeAgents) setMaking(true);
      })
      .catch(() => live && setAgents([]));
    return () => {
      live = false;
    };
  }, [open, agentChoice, spaceId, canMakeAgents]);

  useEffect(() => {
    if (open && mode === "direct" && !members) void loadSpaceMembers(spaceId).catch(() => {});
  }, [open, mode, members, spaceId]);

  useEffect(() => {
    if (!open || !making || engine || !engines) return;
    const first = engines.find((item) => item.installed);
    if (first) setEngine(first.id);
  }, [open, making, engine, engines]);

  const pickedEngine = engines?.find((item) => item.id === engine);

  const close = () => {
    if (saving) return;
    onOpenChange(false);
  };

  const createProblem = () => {
    if (mode === "direct") return peer ? "" : "Pick who to talk to.";
    if (agentChoice && making && !pickedEngine?.installed) return "Pick an installed engine.";
    if (agentChoice && !making && !agentId) return "Pick an agent.";
    return "";
  };

  const create = async (name: string, categoryId: string | null) => {
    if (mode === "direct")
      return spacesAPI.createConversation(spaceId, "", {
        audience: "direct",
        userId: peer,
        categoryId,
      });
    let agent = agentId;
    if (agentChoice && making) {
      const made = await saveAgent(
        {
          name,
          role: "",
          description: "",
          instructions: "",
          icon: "",
          avatar: {},
          reasoning_effort: "",
          enabled: true,
          engine: pickedEngine!.id,
          project_id: "",
        },
        undefined,
        { spaceId },
      );
      if (!made.revision) {
        await removeAgent(made.id).catch(() => undefined);
        throw new Error("The agent couldn't reach the Space. Try again once you're online.");
      }
      agent = made.id;
    }
    return spacesAPI.createConversation(spaceId, name, {
      kind,
      ...(mode === "single" ? { audience: "single" as const } : {}),
      ...(agentChoice ? { agentId: agent } : {}),
      categoryId,
    });
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (saving) return;
    const problem = editing ? "" : createProblem();
    if (problem) {
      setPickError(problem);
      return;
    }
    if (mode !== "direct" && !title.trim()) {
      setNameError("Give the channel a name.");
      return;
    }
    setSaving(true);
    setError("");
    try {
      const name = title.trim().slice(0, 80);
      const known = categories.some((item) => item.id === category) ? category : "";
      let saved = conversation
        ? await spacesAPI.updateConversation(spaceId, conversation.id, name)
        : await create(name, known || null);
      if (conversation && known !== (conversation.category_id ?? "")) {
        const target = channelsIn(channelLayout(conversations, categories), known).filter(
          (item) =>
            item.id !== conversation.id &&
            (channelAudience(item) === "space") === (channelAudience(conversation) === "space"),
        );
        saved = await spacesAPI.placeConversation(
          spaceId,
          conversation.id,
          known || null,
          target.at(-1)?.id ?? null,
        );
      }
      const before = readAllowedRoles(conversation, defaultRoleId, customRoles);
      if (!personal && defaultRoleId && shared && accessChanged(before, access))
        saved = await spacesAPI.setChannelOverwrites(
          spaceId,
          saved.id,
          applyRoleAccess(saved.overwrites, defaultRoleId, customRoles, access, user?.id),
        );
      onSaved(saved);
      onOpenChange(false);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setSaving(false);
    }
  };

  const kinds = kindOptions.filter((option) => modes.some((item) => kindOf(item) === option.value));
  const kindModes = modeOptions[kind].filter((option) => modes.includes(option.value));
  const pickKind = (next: Kind) => {
    const first = modeOptions[next].find((option) => modes.includes(option.value));
    if (first) setMode(first.value);
    setPickError("");
  };
  const namePlaceholder =
    kind === "voice" ? "Lounge" : kind === "agent" ? "Research assistant" : "general";

  return (
    <Dialog open={open} onOpenChange={(next) => (next ? onOpenChange(true) : close())}>
      <DialogContent aria-describedby={undefined} size="md">
        <form onSubmit={(event) => void submit(event)} className="contents">
          <DialogHeader>
            <DialogTitle>{conversation ? "Edit channel" : "New channel"}</DialogTitle>
          </DialogHeader>
          <DialogBody className="grid gap-5">
            {editing || kinds.length < 2 ? null : (
              <ChoiceGroup
                label="Channel type"
                fill
                value={kind}
                onChange={pickKind}
                options={kinds}
              />
            )}
            {editing || kindModes.length < 2 ? null : (
              <ChoiceGroup
                label={kind === "agent" ? "Who uses it" : "Who talks in it"}
                fill
                value={mode}
                onChange={(next) => {
                  setMode(next);
                  setPickError("");
                }}
                options={kindModes}
              />
            )}
            {!editing && mode === "direct" ? (
              <DirectPersonField
                members={members}
                blocked={blocked}
                me={user?.id}
                value={peer}
                error={pickError}
                onPick={(userId) => {
                  setPeer(userId);
                  setPickError("");
                }}
              />
            ) : null}
            {agentChoice ? (
              <ChannelAgentField
                agents={agents}
                value={agentId}
                making={making}
                canMake={canMakeAgents}
                shared={mode === "multi"}
                me={user?.id}
                error={making ? "" : pickError}
                onPick={(agent) => {
                  setAgentId(agent.agent_id);
                  setMaking(false);
                  setPickError("");
                  if (!title.trim()) setTitle(agent.agent_name.slice(0, 80));
                }}
                onMake={() => {
                  setMaking(true);
                  setAgentId("");
                  setPickError("");
                }}
              />
            ) : null}
            {agentChoice && making ? (
              <ChannelEngineField
                engines={engines}
                value={engine}
                error={pickError}
                onChange={(next) => {
                  setEngine(next);
                  setPickError("");
                }}
                onInstall={() => {
                  onOpenChange(false);
                  openAgentsHub("clis");
                }}
              />
            ) : null}
            {mode === "direct" && !editing ? null : (
              <Field label="Name" error={nameError}>
                <Input
                  autoFocus
                  maxLength={80}
                  placeholder={namePlaceholder}
                  value={title}
                  onChange={(event) => {
                    setTitle(event.target.value);
                    setNameError("");
                  }}
                />
              </Field>
            )}
            {categories.length ? (
              <Field label="Category">
                <OptionSelect
                  value={categories.some((item) => item.id === category) ? category : ""}
                  onValueChange={setCategory}
                  options={[
                    { value: "", label: "No category" },
                    ...categories.map((item) => ({ value: item.id, label: item.name })),
                  ]}
                />
              </Field>
            ) : null}
            {editing && conversation?.kind === "agent" ? (
              <ChannelHostingSection
                spaceId={spaceId}
                channelId={conversation.id}
                canManage={canManage}
              />
            ) : null}
            {!personal && defaultRole && shared && (editing || mode !== "direct") ? (
              <ChannelAccessRows
                defaultRole={defaultRole}
                customRoles={customRoles}
                access={access}
                onChange={setAccess}
              />
            ) : null}
            {error ? (
              <SystemErrorNotice
                error={error}
                scope={`social:conversation:${spaceId}`}
                title="Channel could not be saved"
              />
            ) : null}
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" type="button" disabled={saving} onClick={close}>
              Cancel
            </Button>
            <Button variant="primary" type="submit" disabled={saving}>
              {conversation ? "Save" : mode === "direct" ? "Start" : "Create"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
