// T3 model references and key-based highlighting adapted from useComposerMenuItems.ts
// and ComposerCommandMenu.tsx at 3230a8a3. MIT, Copyright (c) 2026 T3 Tools Inc. See NOTICE.
import {
  GitPullRequest,
  FolderKanban,
  Cpu,
  File,
  FileText,
  Folder,
  Globe,
  MessagesSquare,
  ScrollText,
} from "lucide-react";
import { useEffect, useState, type KeyboardEvent, type RefObject } from "react";
import { hasMark, Mark, PaneLoading, SuggestionItem, SuggestionList, Text } from "@misty/ui";
import { mistyEngine } from "@/features/agents/engines/engines_api";
import { commandIcon } from "@/features/agents/conversations/composer/commands/command_icons";
import { catalogFor } from "@/features/agents/conversations/composer/commands/engine_commands";
import { matchMentionEntries, mentionIndex, prefetchMentionIndex } from "./mention_files";
import { useModelMentions } from "./mention_models";
import { useProjectReferences } from "./project_references";
import { useThreadMentions } from "./mention_threads";
import type { ThreadPlace } from "@/features/agents/channel-threads/thread_types";
import { matchPrompts, promptsFor } from "@/features/engine-config/prompts";
import { applyTrigger, filterItems, mentionOf, triggerAt, type Trigger } from "./composer_triggers";

interface Suggestion {
  key: string;
  name: string;
  description: string;
  insert: string;
  icon:
    | "file"
    | "folder"
    | "command"
    | "skill"
    | "browser"
    | "prompt"
    | "model"
    | "thread"
    | "project"
    | "pull";
  current?: () => boolean;
  engine?: string;
  hint?: string;
  origin?: "builtin" | "user" | "project";
  action?: "browser";
  source?: string;
}

const browserCommand: Suggestion = {
  key: "misty:browser",
  name: "browser",
  description: "Do this message's work in Misty's browser",
  insert: "",
  icon: "browser",
  action: "browser",
  source: "Misty",
};

const computerCommand: Suggestion = {
  key: "misty:computer",
  name: "computer",
  description: "Let the engine see and use your screen for this message",
  insert: "/computer ",
  icon: "command",
  source: "Misty",
};

const sourceLabel = { builtin: "", user: "Yours", project: "Project" } as const;

async function suggestionsFor(
  trigger: Trigger,
  engine: string,
  folder: string,
  showSkillsInSlashMenu: boolean,
): Promise<Suggestion[]> {
  if (trigger.kind === "pull") return [];
  if (trigger.kind === "prompt") {
    const prompts = await promptsFor(folder).catch(() => []);
    return [
      ...matchPrompts(prompts, trigger.query).map((entry) => ({
        key: `prompt:${entry.path}`,
        name: entry.name,
        description: entry.description ?? "",
        insert: entry.content,
        icon: "prompt" as const,
        source: entry.scope === "workspace" ? "Project" : "Yours",
      })),
    ];
  }
  const outside = Boolean(engine && engine !== mistyEngine);
  if (trigger.kind === "file") {
    if (!folder) return [];
    const entries = await mentionIndex(folder);
    return matchMentionEntries(entries, folder, trigger.query).map((item) => ({
      key: `file:${item.rel}`,
      name: item.rel,
      description: "",
      insert: mentionOf(item.isDir ? `${item.rel}/` : item.rel),
      icon: item.isDir ? "folder" : "file",
    }));
  }
  const catalog = outside ? await catalogFor(engine, folder) : { commands: [], skills: [] };
  const skills: Suggestion[] = catalog.skills.map((item) => ({
    key: `skill:${item.source}:${item.name}`,
    name: item.name,
    description: item.description,
    insert: item.insert,
    icon: "skill" as const,
    source: sourceLabel[item.source],
  }));
  if (trigger.kind === "command") {
    const engineCommands: Suggestion[] = catalog.commands.map((item) => ({
      key: `command:${item.source}:${item.name}`,
      name: item.name,
      description: item.description,
      insert: item.insert,
      hint: item.argumentHint,
      icon: "command",
      origin: item.source,
      source: sourceLabel[item.source],
    }));
    return filterItems(
      [
        ...(outside ? [browserCommand, computerCommand] : []),
        ...engineCommands,
        ...(showSkillsInSlashMenu ? skills : []),
      ],
      trigger.query,
    );
  }
  return filterItems(skills, trigger.query);
}

const MOST_SHOWN_LISTS = 40;
const listKey = (trigger: Trigger, engine: string, folder: string) =>
  `${trigger.kind}\n${trigger.query}\n${engine}\n${folder}`;

function rememberList(shownLists: Map<string, Suggestion[]>, key: string, list: Suggestion[]) {
  shownLists.delete(key);
  shownLists.set(key, list);
  if (shownLists.size > MOST_SHOWN_LISTS) shownLists.delete(shownLists.keys().next().value!);
}

const icons = {
  file: File,
  folder: Folder,
  skill: ScrollText,
  browser: Globe,
  prompt: FileText,
  thread: MessagesSquare,
  project: FolderKanban,
  pull: GitPullRequest,
};

function iconOf(item: Suggestion) {
  if (item.icon === "model") {
    const id = `engine:${item.engine}`;
    return hasMark(id) ? <Mark of={id} /> : Cpu;
  }
  if (item.icon === "command") return commandIcon(item.name, item.origin);
  return icons[item.icon];
}

const prefixes = { file: "", command: "/", skill: "$", prompt: "!", pull: "" };

const emptyText = {
  file: "No matching files in this folder",
  command: "No matching commands",
  skill: "No skills found for this engine",
  prompt: "No prompts yet",
  pull: "No matching pull requests linked in this thread",
};

export function useComposerSuggestions(input: {
  showSkillsInSlashMenu?: boolean;
  draftScope?: string;
  threadPlace?: ThreadPlace;
  projectReferences?: boolean;
  text: string;
  setText(text: string): void;
  textareaRef: RefObject<HTMLTextAreaElement | null>;
  engine: string;
  folder: string;
  onAction?(action: "browser"): void;
}) {
  const [trigger, setTrigger] = useState<Trigger>();
  const [baseItems, setItems] = useState<Suggestion[]>();
  const [highlight, setHighlight] = useState<{ key: string; pointer: boolean }>();
  const [dismissed, setDismissed] = useState("");
  const [shownLists] = useState(() => new Map<string, Suggestion[]>());
  const { text, engine, folder, textareaRef, showSkillsInSlashMenu = false } = input;
  const query = trigger?.kind === "file" ? trigger.query : "";
  const models = useModelMentions(query, input.draftScope);
  const threads = useThreadMentions(query, input.draftScope, input.threadPlace);
  const projects = useProjectReferences(
    trigger,
    input.draftScope,
    input.projectReferences ? input.threadPlace : undefined,
  );
  const pending = models.pending || threads.pending || projects.pending;
  // Thread links, model discovery and file indexing finish independently. Keep any
  // explicit choice by key when a new group arrives above it.
  const items: Suggestion[] | undefined =
    projects.matches.length || threads.matches.length || models.matches.length
      ? [...projects.matches, ...threads.matches, ...models.matches, ...(baseItems ?? [])]
      : pending && !baseItems?.length
        ? undefined
        : baseItems;
  const selected = Math.max(0, items?.findIndex((item) => item.key === highlight?.key) ?? 0);

  useEffect(() => prefetchMentionIndex(folder), [folder]);

  useEffect(() => {
    const caret = textareaRef.current?.selectionStart ?? text.length;
    const found = triggerAt(text, caret);
    const id = found ? `${found.start}:${found.kind}` : "";
    if (
      !found ||
      id === dismissed ||
      (found.kind === "pull" && (!input.projectReferences || !input.threadPlace?.projectId))
    ) {
      setTrigger(undefined);
      return;
    }
    setTrigger(found);
    setHighlight(undefined);
    const key = JSON.stringify([
      input.draftScope,
      listKey(found, engine, folder),
      showSkillsInSlashMenu,
    ]);
    const known = shownLists.get(key);
    setItems(known);
    let cancelled = false;
    const timer = setTimeout(
      () =>
        void suggestionsFor(found, engine, folder, showSkillsInSlashMenu).then((list) => {
          if (cancelled) return;
          rememberList(shownLists, key, list);
          setItems(list);
        }),
      0,
    );
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [
    text,
    engine,
    folder,
    textareaRef,
    dismissed,
    showSkillsInSlashMenu,
    shownLists,
    input.draftScope,
    input.projectReferences,
    input.threadPlace?.projectId,
  ]);

  useEffect(() => {
    if (!trigger) setItems(undefined);
  }, [trigger]);

  const choose = (item: Suggestion) => {
    if (!trigger) return;
    const area = textareaRef.current;
    if (
      item.current &&
      (!item.current() ||
        area?.value !== text ||
        area.selectionStart !== trigger.end ||
        area.selectionEnd !== trigger.end ||
        text.slice(trigger.start, trigger.end) !==
          (trigger.kind === "pull" ? "#" : trigger.kind === "prompt" ? "!" : "@") + trigger.query)
    ) {
      setTrigger(undefined);
      return;
    }
    if (item.action) input.onAction?.(item.action);
    const range =
      item.current && text[trigger.end] === " " ? { ...trigger, end: trigger.end + 1 } : trigger;
    const next = applyTrigger(text, range, item.insert);
    input.setText(next.text);
    setTrigger(undefined);
    requestAnimationFrame(() => {
      if (!area || area !== textareaRef.current || area.value !== next.text) return;
      area.focus();
      area.setSelectionRange(next.caret, next.caret);
    });
  };

  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>): boolean => {
    if (!trigger) return false;
    const list = items ?? [];
    if (event.key === "Escape") {
      setDismissed(`${trigger.start}:${trigger.kind}`);
      return true;
    }
    if (event.nativeEvent.isComposing) return false;
    if (!list.length) return pending && event.key === "Enter" && !event.shiftKey;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      const step = event.key === "ArrowDown" ? 1 : -1;
      const next = list[(selected + step + list.length) % list.length];
      setHighlight({ key: next.key, pointer: false });
      return true;
    }
    if ((event.key === "Enter" || event.key === "Tab") && !event.shiftKey) {
      choose(list[Math.min(selected, list.length - 1)]);
      return true;
    }
    return false;
  };

  const open = Boolean(trigger);
  const popup = trigger ? (
    <SuggestionList
      followSelection={!highlight?.pointer}
      className={
        "absolute -right-3 bottom-full -left-3 z-[var(--stack-overlay)] mb-4.5 max-h-70 " +
        "overflow-y-auto"
      }
      aria-label={
        {
          pull: "Linked pull requests",
          file:
            projects.matches.length || threads.matches.length
              ? "Thread and context references"
              : models.matches.length
                ? folder
                  ? "Models and files"
                  : "Models"
                : "Files",
          command: "Commands",
          skill: "Skills",
          prompt: "Prompts",
        }[trigger.kind]
      }
    >
      {items === undefined ? (
        <PaneLoading label="Finding matches" inline />
      ) : items.length ? (
        items.map((item, index) => (
          <SuggestionItem
            key={item.key}
            selected={index === selected}
            onPointerDown={() => choose(item)}
            onPointerMove={() => {
              if (!highlight?.pointer || highlight.key !== item.key)
                setHighlight({ key: item.key, pointer: true });
            }}
            icon={iconOf(item)}
            aria-label={
              item.icon === "project" || item.icon === "pull"
                ? `Reference ${item.source} ${item.name} ${item.description}`
                : item.icon === "model"
                  ? `Reference ${item.name} from ${item.source} (${item.key})`
                  : item.icon === "thread"
                    ? `Reference thread ${item.name}${item.description ? " " + item.description : ""}`
                    : undefined
            }
            label={
              <>
                {`${item.icon === "pull" ? "" : item.icon === "model" || item.icon === "thread" || item.icon === "project" ? "@" : prefixes[item.icon === "skill" ? "skill" : trigger.kind]}${item.name}`}
                {item.hint ? (
                  <Text as="span" tone="muted" className="ml-1 inline">
                    {item.hint}
                  </Text>
                ) : null}
                {item.description ? (
                  <Text as="span" tone="muted" className="ml-2 inline">
                    {item.description}
                  </Text>
                ) : null}
              </>
            }
            detail={item.source}
          />
        ))
      ) : (
        <Text size="meta" bare as="p" tone="muted" className="px-3 py-2">
          {trigger.kind === "file" && !folder
            ? "Link a folder to this Space to mention its files"
            : emptyText[trigger.kind]}
        </Text>
      )}
    </SuggestionList>
  ) : null;

  return { open, popup, onKeyDown };
}
