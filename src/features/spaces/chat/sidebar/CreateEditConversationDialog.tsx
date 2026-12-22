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
import { useSpaceRoles } from "@/features/spaces/roles/use_space_roles";
import { useAuth } from "@/features/account";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { loadSpaceMembers } from "@/features/spaces/chat/load_space_members";
import { useBlockedIds } from "@/features/spaces/members/blocks";
import { channelLayout, channelsIn } from "./channel_layout";
import { useSpaceConversations } from "./use_space_conversations";
import { useChannelCreation } from "./NewChannelButton";
import { ChannelAccessRows } from "./ChannelAccessRows";
import { DirectPersonField } from "./DirectPersonField";
import { channelHostingPort } from "../chat_agent_ports";
import {
  accessChanged,
  applyRoleAccess,
  readAllowedRoles,
  type RoleAccess,
} from "./channel_role_access";

type Kind = "text" | "voice";
type Mode = "group" | "direct" | "space_group" | "voice";

const kindOptions: ChoiceGroupOption<Kind>[] = [
  { value: "text", label: "Text", icon: spaceIcons.channel },
  { value: "voice", label: "Voice", icon: spaceIcons.voice },
];

const modeOptions: Record<Kind, ChoiceGroupOption<Mode>[]> = {
  text: [
    { value: "group", label: "Group" },
    { value: "direct", label: "Direct" },
    { value: "space_group", label: "Private group" },
  ],
  voice: [{ value: "voice", label: "Voice" }],
};

function allowedModes(can: { manage: boolean; direct: boolean }): Mode[] {
  return [
    ...(can.manage ? (["group", "voice"] as const) : []),
    ...(can.direct ? (["direct", "space_group"] as const) : []),
  ];
}

const kindOf = (mode: Mode): Kind => (mode === "voice" ? "voice" : "text");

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
  const { manage: canManage, direct: canDirect } = useChannelCreation(spaceId);
  const personal = useSpacesStore(
    (state) => state.spaces.find((space) => space.id === spaceId)?.is_personal,
  );
  const modes = useMemo(
    () => allowedModes({ manage: canManage, direct: canDirect }),
    [canManage, canDirect],
  );
  const [title, setTitle] = useState("");
  const [mode, setMode] = useState<Mode>("group");
  const [peer, setPeer] = useState("");
  const [groupPeers, setGroupPeers] = useState<string[]>([]);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [nameError, setNameError] = useState("");
  const [pickError, setPickError] = useState("");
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
  const ChannelHostingSection = channelHostingPort.maybe();
  const editing = Boolean(conversation);
  const shared = conversation
    ? channelAudience(conversation) === "space"
    : mode === "group" || mode === "voice";

  useEffect(() => {
    if (!open) return;
    setError("");
    setNameError("");
    setPickError("");
    setTitle(conversation?.title ?? "");
    setPeer("");
    setGroupPeers([]);
    setCategory((conversation ? conversation.category_id : startCategory) ?? "");
  }, [open, conversation, startCategory]);

  useEffect(() => {
    if (open) setAccess(readAllowedRoles(conversation, defaultRoleId, customRoles));
  }, [open, conversation, defaultRoleId, customRoles]);

  useEffect(() => {
    if (!modes.includes(mode) && modes[0]) setMode(modes[0]);
  }, [modes, mode]);

  useEffect(() => {
    if (open && (mode === "direct" || mode === "space_group") && !members)
      void loadSpaceMembers(spaceId).catch(() => {});
  }, [open, mode, members, spaceId]);

  const close = () => {
    if (saving) return;
    onOpenChange(false);
  };

  const createProblem = () => {
    if (mode === "direct") return peer ? "" : "Pick who to talk to.";
    if (mode === "space_group")
      return groupPeers.length > 0 ? "" : "Pick at least one person in this Space.";
    return "";
  };

  const create = async (name: string, categoryId: string | null) => {
    if (mode === "direct")
      return spacesAPI.createConversation(spaceId, "", {
        audience: "direct",
        userId: peer,
        categoryId,
      });
    if (mode === "space_group")
      return spacesAPI.createConversation(spaceId, name, {
        audience: "group",
        participantUserIds: groupPeers,
        categoryId,
      });
    return spacesAPI.createConversation(spaceId, name, {
      kind,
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
    if (mode !== "direct" && mode !== "space_group" && !title.trim()) {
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
    kind === "voice"
      ? "Lounge"
      : mode === "space_group"
        ? "Group name (optional)"
        : "general";
  const selectableGroupMembers = useMemo(
    () =>
      (members ?? []).filter(
        (member) => member.user_id !== user?.id && !blocked.has(member.user_id),
      ),
    [members, user?.id, blocked],
  );
  const toggleGroupPeer = (userId: string) => {
    setGroupPeers((current) =>
      current.includes(userId) ? current.filter((id) => id !== userId) : [...current, userId],
    );
    setPickError("");
  };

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
                label="Who talks in it"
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
            {!editing && mode === "space_group" ? (
              <Field label="People in this Space" error={pickError}>
                <div className="grid max-h-48 gap-1.5 overflow-y-auto rounded-md border border-edge p-2">
                  {selectableGroupMembers.length ? (
                    selectableGroupMembers.map((member) => {
                      const checked = groupPeers.includes(member.user_id);
                      return (
                        <label
                          key={member.user_id}
                          className="flex cursor-pointer items-center gap-2 rounded px-2 py-1 text-sm hover:bg-surface-hover"
                        >
                          <input
                            type="checkbox"
                            checked={checked}
                            onChange={() => toggleGroupPeer(member.user_id)}
                          />
                          <span>{member.name || member.email || member.user_id}</span>
                        </label>
                      );
                    })
                  ) : (
                    <span className="px-2 py-1 text-xs text-muted">
                      No other members in this Space.
                    </span>
                  )}
                </div>
              </Field>
            ) : null}
            {mode === "direct" && !editing ? null : (
              <Field label={mode === "space_group" ? "Group name (optional)" : "Name"} error={nameError}>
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
            {ChannelHostingSection && editing && conversation?.kind === "agent" ? (
              <ChannelHostingSection
                spaceId={spaceId}
                channelId={conversation.id}
                canManage={canManage}
              />
            ) : null}
            {!personal &&
            defaultRole &&
            shared &&
            (editing || (mode !== "direct" && mode !== "space_group")) ? (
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
              {conversation
                ? "Save"
                : mode === "direct" || mode === "space_group"
                  ? "Start"
                  : "Create"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
