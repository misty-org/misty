import { useCallback, useEffect, useMemo, useState, type RefObject } from "react";
import { ScrollText } from "lucide-react";
import { SuggestionItem, SuggestionPopup } from "@misty-ui/desktop";
import { putCaret, useMenuChoice } from "@features/agents/composerControls";
import { detectSlashTrigger } from "@misty/agent-kit/composer/slashCommands";
import { loadExtensionHubState } from "@features/settings/extensions/githubRepos";
import { extensionsChanged, readLocalSkills } from "@features/hub/hubSources";
import { installedSkills, isSkillAssignedToBot } from "@features/hub/skillManagement";

interface AssignedBotSkill {
  id: string;
  slug: string;
  name: string;
  description: string;
}

const BOUNDARY_CHARS = new Set(["-", "_", "/", ":", " "]);

function scoreMatch(value: string, query: string, base: number): number | null {
  if (!query) return 0;
  const lower = value.normalize("NFC").toLowerCase();
  if (lower === query) return base;
  if (lower.startsWith(query)) return base + 2;
  const idx = lower.indexOf(query);
  if (idx >= 0) {
    return idx > 0 && BOUNDARY_CHARS.has(lower[idx - 1] ?? "") ? base + 4 : base + 6;
  }
  if (base === 0) {
    let qi = 0;
    for (let i = 0; i < lower.length && qi < query.length; i++) {
      if (lower[i] === query[qi]) qi++;
    }
    if (qi === query.length) return 100 + lower.length - query.length;
  }
  return null;
}

function rankBotSkills(skills: readonly AssignedBotSkill[], rawQuery: string): AssignedBotSkill[] {
  const cleaned = rawQuery.normalize("NFC").trim().toLowerCase().replace(/^\/+/, "");
  const query = cleaned.startsWith("skill:") ? cleaned.slice("skill:".length) : cleaned;
  if (!query || cleaned === "skill") return [...skills];

  const ranked: Array<{ skill: AssignedBotSkill; score: number }> = [];
  for (const skill of skills) {
    const slugScore = scoreMatch(skill.slug, query, 0);
    const nameScore = scoreMatch(skill.name, query, 1);
    const descScore = scoreMatch(skill.description, query, 20);
    const best = Math.min(
      slugScore ?? Number.POSITIVE_INFINITY,
      nameScore ?? Number.POSITIVE_INFINITY,
      descScore ?? Number.POSITIVE_INFINITY,
    );
    if (Number.isFinite(best)) {
      ranked.push({ skill, score: best });
    }
  }
  ranked.sort((a, b) => a.score - b.score || a.skill.slug.localeCompare(b.skill.slug));
  return ranked.map((entry) => entry.skill);
}

async function loadAssignedBotSkills(botId: string): Promise<AssignedBotSkill[]> {
  const [hub, localSkills] = await Promise.all([
    loadExtensionHubState().catch(() => null),
    readLocalSkills().catch(() => []),
  ]);
  if (!hub) return [];
  const bySlug = new Map<string, AssignedBotSkill>();
  for (const { id, slug, name, description } of installedSkills(hub, localSkills)) {
    if (bySlug.has(slug) || !isSkillAssignedToBot(hub.bindings[id]?.bots ?? [], botId)) continue;
    bySlug.set(slug, { id, slug, name, description: description || "Run skill" });
  }
  return [...bySlug.values()].sort((a, b) => a.slug.localeCompare(b.slug));
}

interface UseBotSlashMenuInput {
  botId: string;
  value: string;
  onChange: (value: string) => void;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  disabled?: boolean;
}

/** Slash (`/`) and `$` skill picker in a Bot's chat composer, scoped strictly to skills assigned to that Bot. */
export function useBotSlashMenu({
  botId,
  value,
  onChange,
  textareaRef,
  disabled = false,
}: UseBotSlashMenuInput) {
  const [skills, setSkills] = useState<AssignedBotSkill[]>([]);
  const [dismissedKey, setDismissedKey] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    const load = () =>
      void loadAssignedBotSkills(botId).then((found) => {
        if (active) setSkills(found);
      });
    load();
    const stop = extensionsChanged.listen(load);
    return () => {
      active = false;
      stop();
    };
  }, [botId]);

  const trigger = useMemo(() => {
    if (disabled) return null;
    const caret = textareaRef.current?.selectionStart ?? value.length;
    return detectSlashTrigger(value, caret);
  }, [disabled, textareaRef, value]);

  const triggerKey = trigger ? `${trigger.kind}:${trigger.rangeStart}:${trigger.query}` : null;
  const isDismissed = triggerKey !== null && dismissedKey === triggerKey;

  const items = useMemo(() => {
    if (!trigger || isDismissed || skills.length === 0) return [];
    const sigil = trigger.kind === "skill" ? "$" : "/";
    return rankBotSkills(skills, trigger.query).map((skill) => ({
      ...skill,
      label: `${sigil}${skill.slug}`,
      insert: `${sigil}${skill.slug} `,
    }));
  }, [isDismissed, skills, trigger]);

  const selectItem = useCallback(
    (item: (typeof items)[number]) => {
      if (!trigger) return;
      const nextText =
        value.slice(0, trigger.rangeStart) + item.insert + value.slice(trigger.rangeEnd);
      const nextCursor = trigger.rangeStart + item.insert.length;
      onChange(nextText);
      setDismissedKey(null);
      putCaret(textareaRef, nextCursor);
    },
    [onChange, textareaRef, trigger, value],
  );

  const { index, pick, onKeyDown } = useMenuChoice({
    items,
    restartOn: triggerKey,
    onChoose: selectItem,
    onClose: () => setDismissedKey(triggerKey),
  });

  const popup =
    trigger && !isDismissed && items.length > 0 ? (
      <SuggestionPopup composer aria-label="Bot skills" followSelection>
        {items.map((item, at) => (
          <SuggestionItem
            key={item.id}
            icon={ScrollText}
            label={item.label}
            detail={item.description}
            selected={at === index}
            onPointerMove={() => {
              if (at !== index) pick(at);
            }}
            onPointerDown={() => selectItem(item)}
          />
        ))}
      </SuggestionPopup>
    ) : undefined;

  return { popup, onKeyDown };
}
