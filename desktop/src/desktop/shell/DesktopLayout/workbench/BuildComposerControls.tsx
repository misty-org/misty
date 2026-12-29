import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  CloudUpload,
  Folder,
  FolderGit2,
  GitBranch,
  GitBranchPlus,
  Sparkles,
  Zap,
} from "lucide-react";
import {
  AgentLogo,
  Button,
  MenuCheckItem,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  ModelPicker,
  Text,
  type ActionBarItem,
  type ActionBarMode,
  type ModelPickerModel,
  type PathLineSegment,
} from "@misty/ui";
import { useEngineReadiness, type TerminalAgentId } from "@/features/agents";
import {
  chatEffort,
  engineModels,
  registerComposerControl,
  useChatChoices,
  useComposerChoices,
  useEngineSpeed,
  useModelEfforts,
} from "@/features/agents/composer_controls";
import { registerModelShortcuts } from "@/features/shortcuts";
import { openHubSection } from "@/shared/lib/hub_route";
import {
  effortLabel,
  effortNote,
  modelEfforts,
  shownModel,
  usablePick,
  type EngineModel,
} from "@misty/work/engines/engine_models";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import type { BuildCheckoutMode, BuildThread } from "./build_threads";
import { useAgentsOn } from "./workspaces/elsewhere/agents_elsewhere";
import type { WorkspaceFolder } from "./workspaces/workspace_folder";

export interface EngineOption {
  value: TerminalAgentId;
  label: string;
}

const VALUE_SEPARATOR = "\0";

export function encodeChoice(engine: string, modelId: string): string {
  return `${engine}${VALUE_SEPARATOR}${modelId}`;
}

export function decodeChoice(
  encoded: string,
): { engine: TerminalAgentId; modelId: string; model?: EngineModel } | null {
  const index = encoded.indexOf(VALUE_SEPARATOR);
  if (index <= 0) return null;
  return {
    engine: encoded.slice(0, index) as TerminalAgentId,
    modelId: encoded.slice(index + 1) || "default",
  };
}

/** Loads models across all installed engines so Build can offer one unified searchable model picker. */
export function useAllEngineModels(
  engineOptions: readonly EngineOption[],
  hostId: string | undefined,
): Record<string, EngineModel[]> | undefined {
  const { agents: remoteAgents } = useAgentsOn(hostId);
  const [localByEngine, setLocalByEngine] = useState<Record<string, EngineModel[]>>();
  const engineKey = engineOptions.map((opt) => opt.value).join(",");

  useEffect(() => {
    if (hostId) return;
    if (!engineOptions.length) {
      setLocalByEngine({});
      return;
    }
    let active = true;
    const ids = engineOptions.map((opt) => opt.value);
    void Promise.all(
      ids.map(async (id) => {
        const list = await engineModels(id).catch(() => [] as EngineModel[]);
        return [id, list] as const;
      }),
    ).then((entries) => {
      if (!active) return;
      setLocalByEngine(Object.fromEntries(entries));
    });
    return () => {
      active = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- keyed by engineKey
  }, [engineKey, hostId]);

  return useMemo(() => {
    if (hostId) {
      if (!remoteAgents) return undefined;
      const map: Record<string, EngineModel[]> = {};
      for (const agent of remoteAgents) {
        map[agent.id] = agent.models ?? [];
      }
      return map;
    }
    return localByEngine;
  }, [hostId, localByEngine, remoteAgents]);
}

/** Every agent's models as the picker lists them, and what each one stands for. */
export function pickerCatalog(
  engineOptions: readonly EngineOption[],
  modelsByEngine: Record<string, EngineModel[]> | undefined,
) {
  if (modelsByEngine === undefined) {
    return {
      pickerModels: undefined as ModelPickerModel[] | undefined,
      entryByValue: new Map<
        string,
        { engine: TerminalAgentId; modelId: string; model?: EngineModel }
      >(),
    };
  }
  const pickerModels: ModelPickerModel[] = [];
  const entryByValue = new Map<
    string,
    { engine: TerminalAgentId; modelId: string; model?: EngineModel }
  >();
  for (const option of engineOptions) {
    const raw = modelsByEngine[option.value] ?? [];
    if (raw.length === 0) {
      const value = encodeChoice(option.value, "default");
      pickerModels.push({
        value,
        label: option.label,
        detail: option.value,
        efforts: [],
        keywords: [option.label, option.value],
        section: "main",
        provider: option.label,
      });
      entryByValue.set(value, { engine: option.value, modelId: "default" });
      continue;
    }
    for (const model of raw) {
      const value = encodeChoice(option.value, model.id);
      pickerModels.push({
        value,
        label: model.label,
        detail: model.id !== "default" ? `${option.label} · ${model.id}` : option.label,
        efforts: modelEfforts(option.value, model),
        keywords: [option.label, option.value, model.id, model.label],
        section: model.section === "more" ? "more" : "main",
        provider: option.label,
      });
      entryByValue.set(value, { engine: option.value, modelId: model.id, model });
    }
  }
  return { pickerModels, entryByValue };
}

/** Build's one picker over every installed agent's models, at the end of the composer's bar. */
export function useBuildComposerExtras({
  account,
  thread,
  checkout,
  engineOptions,
  activeEngine,
  activeEngineLabel,
  disabled,
  onSelectEngine,
}: {
  account: string;
  thread: BuildThread;
  checkout?: string;
  engineOptions: readonly EngineOption[];
  activeEngine?: TerminalAgentId;
  activeEngineLabel?: string;
  disabled: boolean;
  onSelectEngine(engine: TerminalAgentId): void;
}): { items: ActionBarItem[]; openModelPicker(): void } {
  const hostId = parseRemoteFolder(checkout)?.hostId;
  const modelsByEngine = useAllEngineModels(engineOptions, hostId);
  const choices = useChatChoices(thread.id);
  const pickerOpenRef = useRef<(() => void) | null>(null);

  const openModelPicker = useCallback(() => {
    pickerOpenRef.current?.();
  }, []);

  const catalog = useMemo(
    () => pickerCatalog(engineOptions, modelsByEngine),
    [engineOptions, modelsByEngine],
  );

  const activeModels = activeEngine ? modelsByEngine?.[activeEngine] : undefined;
  const activeSelection = useMemo(() => {
    if (!activeEngine) {
      return {
        value: "",
        shown: "Choose model",
        effort: "",
        efforts: [] as string[],
        currentModel: undefined as EngineModel | undefined,
      };
    }
    if (!activeModels || activeModels.length === 0) {
      return {
        value: encodeChoice(activeEngine, "default"),
        shown: activeEngineLabel ?? activeEngine,
        effort: "",
        efforts: [] as string[],
        currentModel: undefined as EngineModel | undefined,
      };
    }
    const currentId = usablePick(activeEngine, activeModels, choices.model || "");
    const { current, value: modelId, label } = shownModel(activeModels, currentId);
    const efforts = modelEfforts(activeEngine, current);
    const effort = efforts.length
      ? chatEffort({
          engine: activeEngine,
          modelId,
          model: current,
          chosen: choices.effort || undefined,
        })
      : "";
    return {
      value: encodeChoice(activeEngine, modelId),
      shown: label,
      effort,
      efforts,
      currentModel: current,
    };
  }, [activeEngine, activeEngineLabel, activeModels, choices.effort, choices.model]);

  const speed = useEngineSpeed(hostId ? undefined : activeEngine, activeSelection.currentModel);

  const items = useMemo<ActionBarItem[]>(() => {
    const out: ActionBarItem[] = [];

    if (engineOptions.length > 0) {
      const icon = activeEngine ? <AgentLogo agent={activeEngine} /> : Sparkles;

      const effortFor = (encoded: string) => {
        const parsed = catalog.entryByValue.get(encoded) ?? decodeChoice(encoded);
        if (!parsed) return "";
        const levels = modelEfforts(parsed.engine, parsed.model);
        if (!levels.length) return "";
        return chatEffort({
          engine: parsed.engine,
          modelId: parsed.modelId,
          model: parsed.model,
          chosen: encoded === activeSelection.value ? choices.effort || undefined : undefined,
        });
      };

      const pick = (encoded: string, level: string) => {
        const parsed = catalog.entryByValue.get(encoded) ?? decodeChoice(encoded);
        if (!parsed) return;
        onSelectEngine(parsed.engine);
        useComposerChoices.getState().choose(account, thread.id, {
          model: parsed.modelId,
          effort: level,
        });
        if (parsed.modelId && level) {
          useModelEfforts.getState().remember(parsed.engine, parsed.modelId, level);
        }
      };

      const setEffort = (level: string) => {
        if (!activeEngine) return;
        const parsed = decodeChoice(activeSelection.value);
        const modelId = parsed?.modelId ?? "";
        useComposerChoices.getState().choose(account, thread.id, { effort: level });
        if (modelId && level) {
          useModelEfforts.getState().remember(activeEngine, modelId, level);
        }
      };

      const fallbackRows = (
        <>
          <MenuRadioGroup
            value={activeSelection.value}
            onValueChange={(next) => pick(next, effortFor(next))}
          >
            {(catalog.pickerModels ?? []).map((model) => (
              <MenuRadioItem key={model.value} value={model.value} label={model.label} />
            ))}
          </MenuRadioGroup>
          {activeSelection.efforts.length ? (
            <>
              <MenuSeparator />
              <MenuRadioGroup value={activeSelection.effort} onValueChange={setEffort}>
                {activeSelection.efforts.map((level) => (
                  <MenuRadioItem
                    key={level}
                    value={level}
                    label={effortLabel(level, activeSelection.currentModel)}
                  />
                ))}
              </MenuRadioGroup>
            </>
          ) : null}
          {speed ? (
            <>
              <MenuSeparator />
              <MenuCheckItem
                icon={Zap}
                label={speed.label}
                checked={speed.on}
                onCheckedChange={speed.onChange}
              />
            </>
          ) : null}
        </>
      );

      out.push({
        id: "model",
        icon,
        label: activeSelection.effort
          ? `${activeSelection.shown}, ${effortLabel(activeSelection.effort, activeSelection.currentModel)}`
          : activeSelection.shown,
        priority: 6,
        shrink: true,
        place: "end",
        disabled,
        menu: fallbackRows,
        render: (mode: ActionBarMode) => (
          <ModelPicker
            registerShortcuts={registerModelShortcuts}
            registerControls={(element, control) => {
              const visible = !element.closest("[inert], [aria-hidden='true']");
              if (visible) pickerOpenRef.current = control.open;
              const cleanup = registerComposerControl(element, control);
              return () => {
                if (visible && pickerOpenRef.current === control.open) {
                  pickerOpenRef.current = null;
                }
                cleanup();
              };
            }}
            label="Model"
            icon={icon}
            models={catalog.pickerModels}
            value={activeSelection.value}
            shown={activeSelection.shown}
            effort={activeSelection.effort}
            efforts={activeSelection.efforts}
            effortFor={effortFor}
            effortLabel={(level) => effortLabel(level, activeSelection.currentModel)}
            effortNote={(level) => effortNote(level, activeSelection.currentModel)}
            onPick={pick}
            onEffort={setEffort}
            speed={speed}
            agents={engineOptions.map((option) => ({
              ...option,
              icon: <AgentLogo agent={option.value} />,
            }))}
            onManageAgents={() => openHubSection("engines-clis")}
            align="end"
            mode={mode}
            disabled={disabled}
          />
        ),
      });
    }

    return out;
  }, [
    account,
    activeEngine,
    activeSelection,
    catalog,
    choices.effort,
    disabled,
    engineOptions,
    onSelectEngine,
    speed,
    thread.id,
  ]);

  return { items, openModelPicker };
}

/** Where a Build thread works, after its computer: its folder, then its branch. Before it starts, the
 * branch opens the choice between the folder itself and a worktree of its own. A folder without Git
 * offers to set it up, and one without a remote offers to publish it. */
export function buildPlaceSegments({
  thread,
  folder,
  folderName,
  disabled,
  onSelectMode,
  onInitializeGit,
  onPublish,
}: {
  thread: BuildThread;
  folder?: WorkspaceFolder;
  folderName: string;
  disabled: boolean;
  onSelectMode(mode: BuildCheckoutMode): void;
  onInitializeGit?(): void;
  onPublish?(): void;
}): PathLineSegment[] {
  const place: PathLineSegment[] = [{ id: "folder", icon: Folder, label: folderName }];
  if (!folder) return place;
  if (!folder.git)
    return onInitializeGit && !disabled
      ? [
          ...place,
          {
            id: "checkout",
            icon: GitBranchPlus,
            label: "Initialize Git",
            onSelect: onInitializeGit,
          },
        ]
      : place;
  const publish = onPublish ? (
    <MenuItem icon={CloudUpload} label="Publish repository…" onSelect={onPublish} />
  ) : null;
  const branch =
    thread.worktreeBranch || folder.git.branch?.replace(/^refs\/heads\//, "") || "HEAD";
  if (thread.started)
    return [
      ...place,
      {
        id: "checkout",
        icon: GitBranch,
        label: branch,
        menu: publish && !disabled ? publish : undefined,
      },
    ];
  const worktree = thread.worktreeMode === "worktree";
  return [
    ...place,
    {
      id: "checkout",
      icon: worktree ? FolderGit2 : GitBranch,
      label: worktree ? "New worktree" : `Local (${branch})`,
      menu: disabled ? undefined : (
        <>
          <MenuRadioGroup
            value={thread.worktreeMode}
            onValueChange={(next) => {
              if (next === "local" || next === "worktree") onSelectMode(next);
            }}
          >
            <MenuRadioItem value="local" label={`Local (${branch})`} />
            <MenuRadioItem value="worktree" label="New worktree (.worktrees)" />
          </MenuRadioGroup>
          {publish ? <MenuSeparator /> : null}
          {publish}
        </>
      ),
    },
  ];
}

function signInHint(engine: string): string {
  switch (engine) {
    case "claude":
      return "Sign in to Claude Code in Hub › Agents or run claude auth login in Terminal.";
    case "codex":
      return "Sign in to Codex in Hub › Agents or run codex login in Terminal.";
    case "gemini":
      return "Sign in to Gemini CLI in Hub › Agents or run gemini in Terminal.";
    default:
      return "Sign in to this agent in Hub › Agents before starting a thread.";
  }
}

/** Clear inline recovery notice when no agent CLI is installed or the chosen CLI isn't signed in. */
export function BuildAgentReadinessBanner({
  engine,
  engineLabel,
  hasInstalledAgents,
  loading,
  elsewhere,
  onRecheck,
}: {
  engine?: TerminalAgentId;
  engineLabel?: string;
  hasInstalledAgents: boolean;
  loading: boolean;
  elsewhere?: { hostId: string; name: string; problem?: string };
  onRecheck(): void;
}) {
  const readiness = useEngineReadiness(!elsewhere && engine ? engine : "");

  if (loading) return null;

  if (elsewhere?.problem) {
    return (
      <div className="mb-2 flex items-center justify-between gap-3 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover px-3 py-2">
        <Text size="meta" tone="muted" wrap>
          {elsewhere.problem}
        </Text>
        <Button variant="secondary" onClick={onRecheck}>
          Try again
        </Button>
      </div>
    );
  }

  if (!hasInstalledAgents) {
    return (
      <div className="mb-2 flex items-center justify-between gap-3 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover px-3 py-2">
        <Text size="meta" tone="muted" wrap>
          {elsewhere
            ? `No supported coding agent CLI is installed on ${elsewhere.name}. Install Claude Code or Codex there, then try again.`
            : "No coding agent CLI is installed yet. Install Claude Code or Codex in Hub › Agents."}
        </Text>
        <div className="flex shrink-0 items-center gap-1.5">
          {!elsewhere ? (
            <Button variant="primary" onClick={() => openHubSection("engines-clis")}>
              Open Hub
            </Button>
          ) : null}
          <Button variant="secondary" onClick={onRecheck}>
            Check again
          </Button>
        </div>
      </div>
    );
  }

  if (!elsewhere && engine && readiness.state === "sign-in") {
    return (
      <div className="mb-2 flex items-center justify-between gap-3 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-row-hover px-3 py-2">
        <Text size="meta" tone="muted" wrap>
          {engineLabel ?? engine} isn’t signed in yet. {signInHint(engine)}
        </Text>
        <div className="flex shrink-0 items-center gap-1.5">
          <Button variant="primary" onClick={() => openHubSection("engines-clis")}>
            Sign in
          </Button>
          <Button
            variant="secondary"
            onClick={() => {
              readiness.view.refresh();
              onRecheck();
            }}
          >
            Check again
          </Button>
        </div>
      </div>
    );
  }

  return null;
}
