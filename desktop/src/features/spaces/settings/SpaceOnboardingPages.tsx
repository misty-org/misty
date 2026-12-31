import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Plus, Trash2 } from "lucide-react";
import {
  Button,
  Field,
  IconButton,
  Input,
  OptionSelect,
  PaneLoading,
  SettingsSection,
  Surface,
  Switch,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import type { Space, SpaceConversation, SpaceRoleDef } from "@/features/spaces/api/dto/entities";
import type {
  OnboardingOption,
  OnboardingQuestion,
  WelcomeChecklistItem,
} from "@misty/work/spaces/onboardingApi";
import { spacesAPI } from "@/features/spaces/api/api";
import { useSpaceRoles } from "@/features/spaces/roles/useSpaceRoles";
export { SpaceInviteLinksSection } from "./SpaceInviteLinksSection";

const PRIVILEGED_PERMISSIONS = new Set([
  "administrator",
  "roles.manage",
  "members.ban",
  "members.remove",
  "members.timeout",
  "channels.manage",
  "agent_rules.manage",
  "space.delete",
  "space.transfer",
]);

function isSafeSelfAssignableRole(role: SpaceRoleDef): boolean {
  if (role.is_default) return false;
  return !role.permissions.some((p) => PRIVILEGED_PERMISSIONS.has(p));
}

export function SpaceOnboardingPage({
  space,
  channels,
  bar,
}: {
  space: Space;
  channels: SpaceConversation[];
  bar?: (controls: { start?: ReactNode; actions?: ReactNode }) => ReactNode;
}) {
  const roles = useSpaceRoles(space.id) ?? [];
  const safeRoles = roles.filter(isSafeSelfAssignableRole);
  const textChannels = channels.filter((c) => c.kind !== "voice" && !c.archived_at);

  const [welcomeMsg, setWelcomeMsg] = useState("");
  const [checklist, setChecklist] = useState<WelcomeChecklistItem[]>([]);
  const [questions, setQuestions] = useState<OnboardingQuestion[]>([]);
  const [loading, setLoading] = useState(true);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const [w, o] = await Promise.all([
        spacesAPI.spaceWelcome(space.id),
        spacesAPI.spaceOnboarding(space.id),
      ]);
      setWelcomeMsg(w.welcome_message);
      setChecklist(w.checklist);
      setQuestions(o.questions);
    } catch {
      notify({ message: "Could not load welcome and onboarding settings.", tone: "error" });
    } finally {
      setLoading(false);
    }
  }, [space.id]);

  useEffect(() => {
    void load();
  }, [load]);

  const saveWelcome = async (nextMsg: string, nextList: WelcomeChecklistItem[]) => {
    const prevMsg = welcomeMsg;
    const prevList = checklist;
    setWelcomeMsg(nextMsg);
    setChecklist(nextList);
    try {
      const saved = await spacesAPI.setSpaceWelcome(space.id, {
        welcome_message: nextMsg,
        checklist: nextList.filter((item) => item.title.trim()),
      });
      setWelcomeMsg(saved.welcome_message);
      setChecklist(saved.checklist);
      notify({
        message: "Welcome setup updated.",
        action: {
          label: "Undo",
          onSelect: () => void saveWelcome(prevMsg, prevList),
        },
      });
    } catch (err) {
      setWelcomeMsg(prevMsg);
      setChecklist(prevList);
      notify({
        message: err instanceof Error ? err.message : "Could not save welcome setup.",
        tone: "error",
      });
    }
  };

  const saveQuestions = async (nextQuestions: OnboardingQuestion[]) => {
    const prev = questions;
    setQuestions(nextQuestions);
    try {
      const saved = await spacesAPI.setSpaceOnboarding(space.id, nextQuestions);
      setQuestions(saved.questions);
      notify({
        message: "Onboarding questions updated.",
        action: {
          label: "Undo",
          onSelect: () => void saveQuestions(prev),
        },
      });
    } catch (err) {
      setQuestions(prev);
      notify({
        message: err instanceof Error ? err.message : "Could not save onboarding questions.",
        tone: "error",
      });
    }
  };

  return (
    <div className="flex flex-col gap-6">
      {bar?.({
        start: (
          <Text as="h2" size="control" weight="semibold" tone="bright">
            Welcome and onboarding
          </Text>
        ),
      })}
      {loading ? (
        <PaneLoading label="Loading onboarding settings" inline />
      ) : (
        <>
          <SettingsSection title="Welcome message and checklist">
            <div className="flex flex-col gap-3 p-3">
              <Field label="Greeting for new members">
                <Textarea
                  value={welcomeMsg}
                  rows={3}
                  maxLength={1000}
                  placeholder="Welcome to the Space! Here is how we work together…"
                  onChange={(event) => setWelcomeMsg(event.target.value)}
                  onBlur={() => void saveWelcome(welcomeMsg, checklist)}
                />
              </Field>
              <div className="flex flex-col gap-2">
                <div className="flex items-center justify-between">
                  <Text size="meta" weight="semibold" tone="bright">
                    Starter to-do items
                  </Text>
                  {checklist.length < 10 ? (
                    <Button
                      type="button"
                      size="sm"
                      variant="secondary"
                      icon={Plus}
                      onClick={() =>
                        setChecklist((current) => [
                          ...current,
                          { id: `chk_${Date.now()}`, title: "Introduce yourself", channel_id: "" },
                        ])
                      }
                    >
                      Add item
                    </Button>
                  ) : null}
                </div>
                {checklist.map((item, idx) => (
                  <div key={item.id} className="flex items-center gap-2">
                    <Input
                      className="min-w-0 flex-1"
                      value={item.title}
                      maxLength={120}
                      placeholder="Step title"
                      onChange={(event) => {
                        const next = checklist.map((c, i) =>
                          i === idx ? { ...c, title: event.target.value } : c,
                        );
                        setChecklist(next);
                      }}
                      onBlur={() => void saveWelcome(welcomeMsg, checklist)}
                    />
                    <OptionSelect
                      value={item.channel_id ?? ""}
                      onValueChange={(value) => {
                        const next = checklist.map((c, i) =>
                          i === idx ? { ...c, channel_id: value } : c,
                        );
                        void saveWelcome(welcomeMsg, next);
                      }}
                      options={[
                        { value: "", label: "No channel link" },
                        ...textChannels.map((ch) => ({ value: ch.id, label: `#${ch.title}` })),
                      ]}
                    />
                    <IconButton
                      label="Remove checklist item"
                      onClick={() => {
                        const next = checklist.filter((_, i) => i !== idx);
                        void saveWelcome(welcomeMsg, next);
                      }}
                    >
                      <Trash2 />
                    </IconButton>
                  </div>
                ))}
              </div>
            </div>
          </SettingsSection>

          <SettingsSection
            title="Questions and self-assignable roles"
            action={
              questions.length < 12
                ? {
                    label: "Add question",
                    icon: Plus,
                    onSelect: () => {
                      const next: OnboardingQuestion[] = [
                        ...questions,
                        {
                          id: `q_${Date.now()}`,
                          question: "What brings you here?",
                          multiple: true,
                          required: false,
                          position: questions.length,
                          options: [
                            {
                              id: `o_${Date.now()}`,
                              label: "General updates",
                              emoji: "",
                              channel_ids: [],
                              role_ids: [],
                            },
                          ],
                        },
                      ];
                      void saveQuestions(next);
                    },
                  }
                : undefined
            }
          >
            <div className="flex flex-col gap-3 p-3">
              <Text size="meta" tone="muted" wrap>
                New members answer these to join matching channels and pick safe self-assignable
                roles. Moderator and administrator roles are never offered.
              </Text>
              {questions.map((q, qIdx) => (
                <Surface key={q.id} tone="page" radius="md" className="flex flex-col gap-2.5 p-3">
                  <div className="flex items-center gap-2">
                    <Input
                      className="min-w-0 flex-1"
                      value={q.question}
                      maxLength={200}
                      placeholder="Question text"
                      onChange={(event) => {
                        const next = questions.map((item, i) =>
                          i === qIdx ? { ...item, question: event.target.value } : item,
                        );
                        setQuestions(next);
                      }}
                      onBlur={() => void saveQuestions(questions)}
                    />
                    <div className="flex items-center gap-1.5">
                      <Text size="caption" tone="muted">
                        Multi
                      </Text>
                      <Switch
                        aria-label="Allow multiple choices"
                        checked={q.multiple}
                        onCheckedChange={(checked) => {
                          const next = questions.map((item, i) =>
                            i === qIdx ? { ...item, multiple: checked } : item,
                          );
                          void saveQuestions(next);
                        }}
                      />
                    </div>
                    <IconButton
                      label="Delete question"
                      onClick={() => {
                        const next = questions.filter((_, i) => i !== qIdx);
                        void saveQuestions(next);
                      }}
                    >
                      <Trash2 />
                    </IconButton>
                  </div>

                  <div className="flex flex-col gap-2">
                    {q.options.map((opt, oIdx) => (
                      <div key={opt.id} className="flex items-center gap-2">
                        <Input
                          className="w-40"
                          value={opt.label}
                          maxLength={80}
                          placeholder="Option label"
                          onChange={(event) => {
                            const next = questions.map((item, i) =>
                              i === qIdx
                                ? {
                                    ...item,
                                    options: item.options.map((o, j) =>
                                      j === oIdx ? { ...o, label: event.target.value } : o,
                                    ),
                                  }
                                : item,
                            );
                            setQuestions(next);
                          }}
                          onBlur={() => void saveQuestions(questions)}
                        />
                        <OptionSelect
                          value={opt.channel_ids[0] ?? ""}
                          onValueChange={(value) => {
                            const next = questions.map((item, i) =>
                              i === qIdx
                                ? {
                                    ...item,
                                    options: item.options.map((o, j) =>
                                      j === oIdx ? { ...o, channel_ids: value ? [value] : [] } : o,
                                    ),
                                  }
                                : item,
                            );
                            void saveQuestions(next);
                          }}
                          options={[
                            { value: "", label: "No channel" },
                            ...textChannels.map((ch) => ({ value: ch.id, label: `#${ch.title}` })),
                          ]}
                        />
                        <OptionSelect
                          value={opt.role_ids[0] ?? ""}
                          onValueChange={(value) => {
                            const next = questions.map((item, i) =>
                              i === qIdx
                                ? {
                                    ...item,
                                    options: item.options.map((o, j) =>
                                      j === oIdx ? { ...o, role_ids: value ? [value] : [] } : o,
                                    ),
                                  }
                                : item,
                            );
                            void saveQuestions(next);
                          }}
                          options={[
                            { value: "", label: "No role" },
                            ...safeRoles.map((r) => ({ value: r.id, label: r.name })),
                          ]}
                        />
                        {q.options.length > 1 ? (
                          <IconButton
                            label="Remove option"
                            onClick={() => {
                              const next = questions.map((item, i) =>
                                i === qIdx
                                  ? { ...item, options: item.options.filter((_, j) => j !== oIdx) }
                                  : item,
                              );
                              void saveQuestions(next);
                            }}
                          >
                            <Trash2 />
                          </IconButton>
                        ) : null}
                      </div>
                    ))}
                    {q.options.length < 12 ? (
                      <div>
                        <Button
                          type="button"
                          size="sm"
                          variant="quiet"
                          icon={Plus}
                          onClick={() => {
                            const newOpt: OnboardingOption = {
                              id: `o_${Date.now()}`,
                              label: "New choice",
                              channel_ids: [],
                              role_ids: [],
                            };
                            const next = questions.map((item, i) =>
                              i === qIdx ? { ...item, options: [...item.options, newOpt] } : item,
                            );
                            void saveQuestions(next);
                          }}
                        >
                          Add choice
                        </Button>
                      </div>
                    ) : null}
                  </div>
                </Surface>
              ))}
            </div>
          </SettingsSection>
        </>
      )}
    </div>
  );
}
