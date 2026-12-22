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
  FieldError,
  Input,
  OptionSelect,
  PaneLoading,
  Text,
  spaceIcons,
  type ChoiceGroupOption,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import {
  channelAudience,
  loadSpaceMembers,
  spaceCan,
  spacesAPI,
  useBlockedIds,
  useSpaceConversations,
  useSpacesStore,
  type SpaceConversation,
} from "@/features/spaces";

type Kind = "text" | "voice";
type Mode = "group" | "direct" | "voice";

const kindOptions: ChoiceGroupOption<Kind>[] = [
  { value: "text", label: "Text", icon: spaceIcons.channel },
  { value: "voice", label: "Voice", icon: spaceIcons.voice },
];

const modeOptions: Record<Kind, ChoiceGroupOption<Mode>[]> = {
  text: [
    { value: "group", label: "Group" },
    { value: "direct", label: "Direct" },
  ],
  voice: [{ value: "voice", label: "Voice" }],
};

const kindOf = (mode: Mode): Kind => (mode === "voice" ? "voice" : "text");

export function MobileChannelDialog({
  spaceId,
  open,
  onOpenChange,
  conversation = null,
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
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const referenceOnly = useSpacesStore((state) => state.referenceOnly);
  const live = Boolean(space) && !referenceOnly;
  const canManage = live && (space?.role === "owner" || spaceCan(space, "channels.manage"));
  const canDirect = live && spaceCan(space, "direct.start");

  const modes = useMemo<Mode[]>(
    () => [
      ...(canManage ? (["group", "voice"] as const) : []),
      ...(canDirect ? (["direct"] as const) : []),
    ],
    [canManage, canDirect],
  );

  const { user } = useAuth();
  const members = useSpacesStore((state) => state.membersBySpace[spaceId]);
  const blocked = useBlockedIds();
  const { conversations, categories } = useSpaceConversations(spaceId);

  const [title, setTitle] = useState("");
  const [mode, setMode] = useState<Mode>("group");
  const [peer, setPeer] = useState("");
  const [category, setCategory] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [nameError, setNameError] = useState("");
  const [pickError, setPickError] = useState("");

  const editing = Boolean(conversation);
  const kind = kindOf(mode);

  useEffect(() => {
    if (!open) return;
    setError("");
    setNameError("");
    setPickError("");
    setTitle(conversation?.title ?? "");
    setPeer("");
    setCategory((conversation ? conversation.category_id : startCategory) ?? "");
  }, [open, conversation, startCategory]);

  useEffect(() => {
    if (!modes.includes(mode) && modes[0]) setMode(modes[0]);
  }, [modes, mode]);

  useEffect(() => {
    if (!open || mode !== "direct" || members) return;
    void loadSpaceMembers(spaceId).catch(() => undefined);
  }, [open, mode, members, spaceId]);

  const directPeers = useMemo(
    () =>
      (members ?? []).filter(
        (member) => member.user_id !== user?.id && !blocked.has(member.user_id),
      ),
    [members, user?.id, blocked],
  );

  const close = () => {
    if (saving) return;
    onOpenChange(false);
  };

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    if (saving) return;
    if (!editing) {
      if (mode === "direct" && !peer) {
        setPickError("Pick who to talk to.");
        return;
      }
    }
    if ((editing || mode !== "direct") && !title.trim()) {
      setNameError("Give the channel a name.");
      return;
    }

    setSaving(true);
    setError("");
    try {
      const name = title.trim().slice(0, 80);
      const known = categories.some((item) => item.id === category) ? category : "";
      let saved: SpaceConversation;
      if (conversation) {
        saved = await spacesAPI.updateConversation(spaceId, conversation.id, name);
        if (known !== (conversation.category_id ?? "")) {
          const sameGroup = conversations.filter(
            (item) =>
              item.id !== conversation.id &&
              (item.category_id ?? "") === known &&
              (channelAudience(item) === "space") === (channelAudience(conversation) === "space"),
          );
          saved = await spacesAPI.placeConversation(
            spaceId,
            conversation.id,
            known || null,
            sameGroup.at(-1)?.id ?? null,
          );
        }
      } else if (mode === "direct") {
        saved = await spacesAPI.createConversation(spaceId, "", {
          audience: "direct",
          userId: peer,
          categoryId: known || null,
        });
      } else {
        saved = await spacesAPI.createConversation(spaceId, name, {
          kind,
          categoryId: known || null,
        });
      }
      onSaved(saved);
      onOpenChange(false);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The channel couldn’t be saved.");
    } finally {
      setSaving(false);
    }
  };

  const kinds = kindOptions.filter((option) => modes.some((item) => kindOf(item) === option.value));
  const kindModes = modeOptions[kind].filter((option) => modes.includes(option.value));
  const namePlaceholder = kind === "voice" ? "Lounge" : "general";

  return (
    <Dialog open={open} onOpenChange={(next) => (next ? onOpenChange(true) : close())}>
      <DialogContent aria-describedby={undefined} size="md">
        <form onSubmit={(event) => void submit(event)} className="contents">
          <DialogHeader>
            <DialogTitle>{editing ? "Edit channel" : "New channel"}</DialogTitle>
          </DialogHeader>
          <DialogBody className="grid gap-4">
            {editing || kinds.length < 2 ? null : (
              <ChoiceGroup
                label="Channel type"
                fill
                value={kind}
                onChange={(next) => {
                  const first = modeOptions[next].find((option) => modes.includes(option.value));
                  if (first) setMode(first.value);
                  setPickError("");
                }}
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
              <Field label="Person" error={pickError || undefined}>
                {!members ? (
                  <PaneLoading label="Loading members" row />
                ) : directPeers.length ? (
                  <OptionSelect
                    value={peer}
                    placeholder="Pick a member"
                    onValueChange={(value) => {
                      setPeer(value);
                      setPickError("");
                    }}
                    options={directPeers.map((member) => ({
                      value: member.user_id,
                      label: member.name,
                    }))}
                  />
                ) : (
                  <Text size="meta" tone="muted">
                    No other members in this Space yet.
                  </Text>
                )}
              </Field>
            ) : null}
            {mode === "direct" && !editing ? null : (
              <Field label="Name" error={nameError || undefined}>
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
            <FieldError message={error || undefined} />
          </DialogBody>
          <DialogFooter>
            <Button variant="quiet" size="lg" type="button" disabled={saving} onClick={close}>
              Cancel
            </Button>
            <Button variant="primary" size="lg" type="submit" disabled={saving}>
              {editing ? "Save" : mode === "direct" ? "Start" : "Create"}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}
