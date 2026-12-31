import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { Compass, X } from "lucide-react";
import {
  Button,
  Checkbox,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  EmptyState,
  IconButton,
  PaneLoading,
  RoleDot,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import type { SpaceOnboardingState, SpaceWelcome } from "@misty/work/spaces/onboardingApi";
import { spacesAPI } from "@/features/spaces/api/api";
import { conversationPath } from "@/features/spaces/chat/chatRoute";
import { reloadSpaceConversations } from "@/features/spaces/chat/spaceConversationsResource";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";

export function SpaceWelcomeBanner({ spaceId }: { spaceId: string }) {
  const navigate = useNavigate();
  const [welcome, setWelcome] = useState<SpaceWelcome | null>(null);

  useEffect(() => {
    let active = true;
    void spacesAPI
      .spaceWelcome(spaceId)
      .then((res) => {
        if (active) setWelcome(res);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [spaceId]);

  if (!welcome || welcome.dismissed) return null;
  if (!welcome.welcome_message && welcome.checklist.length === 0) return null;

  const toggleItem = (id: string) => {
    const next = welcome.checked_ids.includes(id)
      ? welcome.checked_ids.filter((item) => item !== id)
      : [...welcome.checked_ids, id];
    setWelcome({ ...welcome, checked_ids: next });
    void spacesAPI
      .updateMyWelcomeProgress(spaceId, { checked_ids: next })
      .then(setWelcome)
      .catch(() => undefined);
  };

  const dismiss = () => {
    setWelcome({ ...welcome, dismissed: true });
    void spacesAPI
      .updateMyWelcomeProgress(spaceId, { checked_ids: welcome.checked_ids, dismissed: true })
      .catch(() => undefined);
  };

  return (
    <Surface tone="faint" radius="xl" className="mx-4 mt-3 flex flex-col gap-2.5 p-3.5">
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0 flex-1">
          <Text as="p" size="control" weight="semibold" tone="bright" className="m-0">
            Welcome
          </Text>
          {welcome.welcome_message ? (
            <Text as="p" size="meta" tone="default" wrap className="mt-1 mb-0 whitespace-pre-wrap">
              {welcome.welcome_message}
            </Text>
          ) : null}
        </div>
        <IconButton label="Dismiss welcome" onClick={dismiss}>
          <X />
        </IconButton>
      </div>
      {welcome.checklist.length > 0 ? (
        <div className="flex flex-col gap-1.5">
          {welcome.checklist.map((item) => {
            const checked = welcome.checked_ids.includes(item.id);
            return (
              <div key={item.id} className="flex items-center justify-between gap-2">
                <div className="flex min-w-0 items-center gap-2">
                  <Checkbox
                    aria-label={item.title}
                    checked={checked}
                    onCheckedChange={() => toggleItem(item.id)}
                  />
                  <Text
                    size="meta"
                    tone={checked ? "muted" : "default"}
                    className={checked ? "line-through" : undefined}
                  >
                    {item.title}
                  </Text>
                </div>
                {item.channel_id ? (
                  <Button
                    type="button"
                    size="sm"
                    variant="quiet"
                    onClick={() => navigate(conversationPath(spaceId, { id: item.channel_id! }))}
                  >
                    Open
                  </Button>
                ) : null}
              </div>
            );
          })}
        </div>
      ) : null}
    </Surface>
  );
}

export function ChannelsAndRolesDialog({
  spaceId,
  open,
  onOpenChange,
}: {
  spaceId: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const [state, setState] = useState<SpaceOnboardingState | null>(null);
  const [loading, setLoading] = useState(true);
  const [selectedOptions, setSelectedOptions] = useState<Set<string>>(() => new Set());
  const [selectedRoles, setSelectedRoles] = useState<Set<string>>(() => new Set());
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    let active = true;
    setLoading(true);
    void spacesAPI
      .spaceOnboarding(spaceId)
      .then((res) => {
        if (!active) return;
        setState(res);
        setSelectedRoles(new Set(res.my_role_ids));
        const preselected = new Set<string>();
        for (const q of res.questions) {
          for (const opt of q.options) {
            const hasRole = opt.role_ids.some((rid) => res.my_role_ids.includes(rid));
            const hasChan = opt.channel_ids.some((cid) => res.my_joined_channel_ids.includes(cid));
            if (hasRole || hasChan) preselected.add(opt.id);
          }
        }
        setSelectedOptions(preselected);
      })
      .catch(() => {
        if (active) notify({ message: "Could not load channels and roles.", tone: "error" });
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [open, spaceId]);

  const applySelection = async (nextOptions: Set<string>, nextRoles: Set<string>) => {
    if (saving) return;
    setSaving(true);
    try {
      const updated = await spacesAPI.submitMyOnboarding(spaceId, {
        option_ids: Array.from(nextOptions),
        role_ids: Array.from(nextRoles),
      });
      setState(updated);
      await Promise.all([
        reloadSpaceConversations(spaceId).catch(() => undefined),
        useSpacesStore
          .getState()
          .loadMembers(spaceId)
          .catch(() => undefined),
      ]);
      notify({ message: "Updated your channels and roles." });
    } catch (err) {
      notify({
        message: err instanceof Error ? err.message : "Could not update your selections.",
        tone: "error",
      });
    } finally {
      setSaving(false);
    }
  };

  const toggleOption = (qId: string, optId: string, multiple: boolean) => {
    const nextOpts = new Set(selectedOptions);
    if (!multiple) {
      const q = state?.questions.find((item) => item.id === qId);
      for (const o of q?.options ?? []) nextOpts.delete(o.id);
    }
    if (selectedOptions.has(optId)) nextOpts.delete(optId);
    else nextOpts.add(optId);
    setSelectedOptions(nextOpts);
    void applySelection(nextOpts, selectedRoles);
  };

  const toggleRole = (roleId: string) => {
    const nextRoles = new Set(selectedRoles);
    if (nextRoles.has(roleId)) nextRoles.delete(roleId);
    else nextRoles.add(roleId);
    setSelectedRoles(nextRoles);
    void applySelection(selectedOptions, nextRoles);
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Channels and roles</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          {loading ? (
            <PaneLoading label="Loading channels and roles" inline />
          ) : !state ||
            (state.questions.length === 0 && state.self_assignable_roles.length === 0) ? (
            <EmptyState inline icon={Compass} title="No onboarding choices configured" />
          ) : (
            <>
              {state.questions.map((q) => (
                <div key={q.id} className="flex flex-col gap-2">
                  <Text size="control" weight="semibold" tone="bright">
                    {q.question}
                  </Text>
                  <div className="flex flex-wrap gap-1.5">
                    {q.options.map((opt) => {
                      const active = selectedOptions.has(opt.id);
                      return (
                        <Button
                          key={opt.id}
                          type="button"
                          size="sm"
                          variant={active ? "primary" : "secondary"}
                          disabled={saving}
                          onClick={() => toggleOption(q.id, opt.id, q.multiple)}
                        >
                          {opt.emoji ? `${opt.emoji} ${opt.label}` : opt.label}
                        </Button>
                      );
                    })}
                  </div>
                </div>
              ))}

              {state.self_assignable_roles.length > 0 ? (
                <div className="flex flex-col gap-2">
                  <Text size="control" weight="semibold" tone="bright">
                    Pick your roles
                  </Text>
                  <div className="flex flex-wrap gap-1.5">
                    {state.self_assignable_roles.map((role) => {
                      const active = selectedRoles.has(role.id);
                      return (
                        <Button
                          key={role.id}
                          type="button"
                          size="sm"
                          variant={active ? "primary" : "secondary"}
                          disabled={saving}
                          onClick={() => toggleRole(role.id)}
                        >
                          <RoleDot color={role.color} />
                          {role.icon ? `${role.icon} ${role.name}` : role.name}
                        </Button>
                      );
                    })}
                  </div>
                </div>
              ) : null}
            </>
          )}
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
