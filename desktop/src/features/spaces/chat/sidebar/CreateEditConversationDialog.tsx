import { useEffect, useMemo, useState, type FormEvent } from "react";
import { MessagesSquare } from "lucide-react";
import {
  Button,
  Checkbox,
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
  SettingsRow,
  Switch,
  Text,
  Textarea,
  spaceIcons,
  type ChoiceGroupOption,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import { channelAudience } from "@misty/work/spaces/channelAudience";
import { SystemErrorNotice } from "@/shared/platform/systemErrors";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { useSpaceRoles } from "@/features/spaces/roles/useSpaceRoles";
import { useAuth } from "@/features/account";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { loadSpaceMembers } from "@/features/spaces/chat/loadSpaceMembers";
import { useBlockedIds } from "@/features/spaces/members/blocks";
import { useSpaceConversations } from "./useSpaceConversations";
import { useChannelCreation } from "./NewChannelButton";
import { ChannelAccessRows } from "./ChannelAccessRows";
import { DirectPersonField } from "./DirectPersonField";
import { readAllowedRoles, type RoleAccess } from "@misty/work/spaces/channelRoleAccess";
import {
  allowedModes,
  channelNameLimit,
  channelProblem,
  saveChannel,
  type ChannelDraft,
  type ChannelMode,
} from "@misty/work/spaces/saveChannel";

type Kind = "text" | "forum" | "voice";
type Mode = ChannelMode;

const kindOptions: ChoiceGroupOption<Kind>[] = [
  { value: "text", label: "Text", icon: spaceIcons.channel },
  { value: "forum", label: "Forum", icon: MessagesSquare },
  { value: "voice", label: "Voice", icon: spaceIcons.voice },
];

const modeOptions: Record<Kind, ChoiceGroupOption<Mode>[]> = {
  text: [
    { value: "group", label: "Group" },
    { value: "direct", label: "Direct" },
    { value: "space_group", label: "Private group" },
  ],
  forum: [{ value: "forum", label: "Forum" }],
  voice: [{ value: "voice", label: "Voice" }],
};

const kindOf = (mode: Mode): Kind =>
  mode === "voice" ? "voice" : mode === "forum" ? "forum" : "text";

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
  const modes = useMemo(
    () => allowedModes({ manage: canManage, direct: canDirect }),
    [canManage, canDirect],
  );
  const [title, setTitle] = useState("");
  const [topic, setTopic] = useState("");
  const [isAnnouncement, setIsAnnouncement] = useState(false);
  const [forumGuidelines, setForumGuidelines] = useState("");
  const [forumRequireTag, setForumRequireTag] = useState(false);
  const [forumDefaultLayout, setForumDefaultLayout] = useState<"list" | "gallery">("list");
  const [userLimit, setUserLimit] = useState("0");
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
  const editing = Boolean(conversation);
  const shared = conversation
    ? channelAudience(conversation) === "space"
    : mode === "group" || mode === "voice" || mode === "forum";

  useEffect(() => {
    if (!open) return;
    setError("");
    setNameError("");
    setPickError("");
    setTitle(conversation?.title ?? "");
    setTopic(conversation?.topic ?? "");
    setIsAnnouncement(Boolean(conversation?.is_announcement));
    setForumGuidelines(conversation?.forum_guidelines ?? "");
    setForumRequireTag(Boolean(conversation?.forum_require_tag));
    setForumDefaultLayout(conversation?.forum_default_layout === "gallery" ? "gallery" : "list");
    setUserLimit(String(conversation?.user_limit ?? 0));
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
    if (open && (mode === "direct" || mode === "space_group" || mode === "group") && !members)
      void loadSpaceMembers(spaceId).catch(() => {});
  }, [open, mode, members, spaceId]);

  const close = () => {
    if (saving) return;
    onOpenChange(false);
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (saving) return;
    const draft: ChannelDraft = {
      title,
      topic: shared ? topic : undefined,
      mode,
      isAnnouncement: !editing && mode === "group" ? isAnnouncement : undefined,
      forumGuidelines: !editing && mode === "forum" ? forumGuidelines : undefined,
      forumRequireTag: !editing && mode === "forum" ? forumRequireTag : undefined,
      forumDefaultLayout: !editing && mode === "forum" ? forumDefaultLayout : undefined,
      people: mode === "direct" ? (peer ? [peer] : []) : groupPeers,
      categoryId: category,
      access,
    };
    const problem = channelProblem(draft, editing);
    setPickError(problem?.people ?? "");
    setNameError(problem?.title ?? "");
    if (problem) return;
    setSaving(true);
    setError("");
    try {
      let saved = await saveChannel(
        spacesAPI,
        draft,
        { id: spaceId, conversations, categories, roles, me: user?.id },
        conversation,
      );
      const isVoiceChannel = (conversation?.kind ?? kind) === "voice";
      const parsedLimit = Math.max(0, Math.min(15, Number(userLimit) || 0));
      if (isVoiceChannel && parsedLimit !== (saved.user_limit ?? 0)) {
        saved = await spacesAPI.setVoiceChannelUserLimit(spaceId, saved.id, parsedLimit);
      }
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
      : kind === "forum"
        ? "feedback"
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
            {!editing && (mode === "space_group" || mode === "group") ? (
              <Field
                label={mode === "group" ? "Add people (optional)" : "People in this Space"}
                error={pickError}
              >
                <div className="grid max-h-48 gap-1.5 overflow-y-auto rounded-md border border-edge p-2">
                  {selectableGroupMembers.length ? (
                    selectableGroupMembers.map((member) => {
                      const checked = groupPeers.includes(member.user_id);
                      return (
                        <Text
                          as="label"
                          bare
                          size="control"
                          key={member.user_id}
                          className="flex cursor-pointer items-center gap-2 rounded px-2 py-1 hover:bg-surface-hover"
                        >
                          <Checkbox
                            checked={checked}
                            onCheckedChange={() => toggleGroupPeer(member.user_id)}
                          />
                          <span>{member.name || member.email || member.user_id}</span>
                        </Text>
                      );
                    })
                  ) : (
                    <Text size="caption" tone="muted" className="px-2 py-1" wrap>
                      No other members in this Space.
                    </Text>
                  )}
                </div>
              </Field>
            ) : null}
            {mode === "direct" && !editing ? null : (
              <Field
                label={mode === "space_group" ? "Group name (optional)" : "Name"}
                error={nameError}
              >
                <Input
                  autoFocus
                  maxLength={channelNameLimit}
                  placeholder={namePlaceholder}
                  value={title}
                  onChange={(event) => {
                    setTitle(event.target.value);
                    setNameError("");
                  }}
                />
              </Field>
            )}
            {shared ? (
              <Field label="Topic (optional)">
                <Input
                  maxLength={500}
                  placeholder="What this channel is for"
                  value={topic}
                  onChange={(event) => setTopic(event.target.value)}
                />
              </Field>
            ) : null}
            {(conversation?.kind ?? kind) === "voice" ? (
              <Field label="People limit">
                <OptionSelect
                  value={userLimit}
                  onValueChange={setUserLimit}
                  options={[
                    { value: "0", label: "No limit (up to 15)" },
                    ...[2, 3, 4, 5, 6, 8, 10, 12, 15].map((n) => ({
                      value: String(n),
                      label: `${n} people`,
                    })),
                  ]}
                />
              </Field>
            ) : null}
            {!editing && mode === "group" ? (
              <SettingsRow
                label="Announcement channel"
                description="Read-only for members unless a role lets them post."
              >
                <Switch checked={isAnnouncement} onCheckedChange={setIsAnnouncement} />
              </SettingsRow>
            ) : null}
            {!editing && mode === "forum" ? (
              <>
                <Field label="Default view">
                  <ChoiceGroup
                    label="Default view"
                    fill
                    value={forumDefaultLayout}
                    onChange={(next) => setForumDefaultLayout(next)}
                    options={[
                      { value: "list", label: "List" },
                      { value: "gallery", label: "Gallery" },
                    ]}
                  />
                </Field>
                <SettingsRow
                  label="Require a tag"
                  description="People pick at least one tag before publishing a post."
                >
                  <Switch checked={forumRequireTag} onCheckedChange={setForumRequireTag} />
                </SettingsRow>
                <Field label="Posting guidelines (optional)">
                  <Textarea
                    rows={3}
                    maxLength={2000}
                    placeholder="What makes a great post here?"
                    value={forumGuidelines}
                    onChange={(event) => setForumGuidelines(event.target.value)}
                  />
                </Field>
              </>
            ) : null}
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
            {defaultRole && shared && (editing || (mode !== "direct" && mode !== "space_group")) ? (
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
