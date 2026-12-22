import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { FolderOpen, Plus } from "lucide-react";
import {
  Badge,
  Button,
  EmptyState,
  HubEntryRow,
  HubFilterChips,
  HubInspector,
  HubRegistryLayout,
  ProjectSkillDialog,
  Text,
  notify,
  type DiscoveredSkill,
} from "@misty/ui";
import { ENGINE_NAMES, OFFERED_ENGINES, type EngineId } from "@/features/engine-config/channels";
import {
  skillsAndProjectAPI,
  type SharedSkillEntry,
} from "@/features/agents/tools/skills_and_project_api";
import { catalogRows } from "@/features/agents/skills/SkillsPage";
import { pickPaths } from "@/shared/lib/file_pick";
import { revealInSystem } from "@/shared/platform/open_external_link";
import { markForEngine } from "./brand_helpers";

function sourceLabel(kind: DiscoveredSkill["sourceKind"]) {
  switch (kind) {
    case "repo":
      return "Workspace";
    case "home":
      return "Home CLI";
    case "plugin":
      return "Plugin";
    case "bundled":
    default:
      return "Bundled";
  }
}

export function HubSkillsView({
  scope,
  query,
  refreshToken,
  initialSelectedId,
}: {
  scope: string;
  query: string;
  refreshToken: number;
  initialSelectedId?: string | null;
}) {
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const [creating, setCreating] = useState(false);
  const [folder, setFolder] = useState("");
  const [localRefresh, setLocalRefresh] = useState(0);
  const [engineFilter, setEngineFilter] = useState<string>("all");
  const [selectedId, setSelectedId] = useState<string | null>(initialSelectedId ?? null);
  const [mobileOpen, setMobileOpen] = useState(false);
  const [reviewState, setReviewState] = useState<{
    id: string;
    content?: string;
    error?: string;
    loading: boolean;
  } | null>(null);
  const [scan, setScan] = useState<{
    folder: string;
    skills: DiscoveredSkill[];
    failure?: string;
  }>();

  useEffect(() => {
    let current = true;
    void Promise.allSettled(
      OFFERED_ENGINES.map(async (engine) => ({
        engine,
        skills: await skillsAndProjectAPI.discoverEngineSkills(engine, folder),
      })),
    ).then((results) => {
      if (!current) return;
      const skills = catalogRows(
        results.flatMap((result) =>
          result.status === "fulfilled"
            ? [result.value as { engine: EngineId; skills: SharedSkillEntry[] }]
            : [],
        ),
      );
      const failed = results.flatMap((result, index) =>
        result.status === "rejected" ? [ENGINE_NAMES[OFFERED_ENGINES[index]]] : [],
      );
      const failure = failed.length
        ? `Couldn't scan skills for ${failed.join(", ")}.${folder ? " Choose a folder already linked to this profile." : ""}`
        : undefined;
      setScan({ folder, skills, failure });
      setSelectedId((prev) => {
        if (initialSelectedId && skills.some((s) => s.id === initialSelectedId)) {
          return initialSelectedId;
        }
        if (prev && skills.some((s) => s.id === prev)) return prev;
        return skills[0]?.id ?? null;
      });
    });
    return () => {
      current = false;
    };
  }, [folder, refreshToken, localRefresh, initialSelectedId]);

  async function chooseFolder(create = false) {
    try {
      const [next] = await pickPaths({ folders: true, title: "Choose a linked workspace" });
      if (next && mounted.current) {
        setFolder(next);
        if (create) setCreating(true);
      }
    } catch {
      if (mounted.current) notify({ tone: "error", message: "Couldn't choose a workspace." });
    }
  }

  const allSkills = scan?.skills ?? [];
  const q = query.trim().toLowerCase();
  const visible = allSkills.filter((skill) => {
    if (
      engineFilter !== "all" &&
      !skill.providers.some((p) => p.id === engineFilter)
    ) {
      return false;
    }
    if (!q) return true;
    return `${skill.name} ${skill.description ?? ""} ${skill.providers.map((p) => p.label).join(" ")} ${sourceLabel(skill.sourceKind)}`
      .toLowerCase()
      .includes(q);
  });

  const selected = visible.find((s) => s.id === selectedId) ?? visible[0];

  const loadReview = async (skill: DiscoveredSkill) => {
    if (!scope || skill.updatedAt === undefined || (!folder && skill.sourceKind === "repo")) return;
    setReviewState({ id: skill.id, loading: true });
    try {
      const result = await skillsAndProjectAPI.reviewSkill(
        scope,
        skill.sourceKind === "repo" ? folder : null,
        skill.skillFilePath,
        skill.updatedAt,
      );
      if (mounted.current) {
        setReviewState({
          id: skill.id,
          content: typeof result === "string" ? result : JSON.stringify(result, null, 2),
          loading: false,
        });
      }
    } catch (cause) {
      if (mounted.current) {
        setReviewState({
          id: skill.id,
          error: cause instanceof Error ? cause.message : String(cause),
          loading: false,
        });
      }
    }
  };

  const filterOptions = [
    { value: "all", label: "All" },
    ...OFFERED_ENGINES.map((engine) => ({ value: engine, label: ENGINE_NAMES[engine] })),
  ];

  const inspector = selected ? (
    <HubInspector
      itemKey={selected.id}
      title={selected.name}
      subtitle={selected.providers.map((p) => p.label).join(" · ")}
      source={sourceLabel(selected.sourceKind)}
      summary={selected.description || `Discovered from ${sourceLabel(selected.sourceKind)}.`}
      mark={markForEngine(selected.providers[0]?.id)}
      fallbackIcon="skill"
      details={[
        { label: "Scope", value: sourceLabel(selected.sourceKind) },
        { label: "Location", value: selected.skillFilePath, mono: true },
        { label: "Engines", value: selected.providers.map((p) => p.label).join(", ") },
      ]}
      onClose={() => setMobileOpen(false)}
      footerStart={
        scope && selected.updatedAt !== undefined && (folder || selected.sourceKind !== "repo") ? (
          <Button
            size="sm"
            variant="quiet"
            disabled={reviewState?.id === selected.id && reviewState.loading}
            onClick={() => void loadReview(selected)}
          >
            {reviewState?.id === selected.id && reviewState.loading ? "Reviewing…" : "Review"}
          </Button>
        ) : null
      }
      footerEnd={
        <Button
          size="sm"
          variant="secondary"
          onClick={() => void revealInSystem(selected.skillFilePath)}
        >
          Reveal file
        </Button>
      }
    >
      <div className="flex flex-wrap gap-1.5">
        {selected.providers.map((provider) => (
          <Badge key={provider.id} variant="outline">
            {provider.label}
          </Badge>
        ))}
      </div>
      {reviewState?.id === selected.id && reviewState.error ? (
        <Text size="caption" tone="danger" role="alert">
          {reviewState.error}
        </Text>
      ) : null}
      {reviewState?.id === selected.id && reviewState.content ? (
        <pre className="misty-scrollbar-stable max-h-56 overflow-auto whitespace-pre-wrap break-words rounded-lg border border-charcoal-border bg-charcoal-bg p-2.5 font-mono text-micro text-cream">
          {reviewState.content}
        </pre>
      ) : null}
      <Text size="caption" tone="muted" wrap>
        Discovered read-only from local provider CLI directories. Misty never modifies external CLI configs.
      </Text>
    </HubInspector>
  ) : null;

  return (
    <>
      <HubRegistryLayout
        banner={
          scan?.failure ? (
            <div className="rounded-lg border border-tone-amber/30 bg-tone-amber/10 px-3 py-2 text-caption text-cream">
              {scan.failure}
            </div>
          ) : null
        }
        subHeader={
          <>
            <HubFilterChips
              ariaLabel="Skill engine"
              options={filterOptions}
              value={engineFilter}
              onChange={setEngineFilter}
            />
            <div className="flex shrink-0 items-center gap-1.5">
              <Button size="sm" variant="quiet" onClick={() => void chooseFolder(false)}>
                <FolderOpen />
                {folder ? folder.split(/[\\/]/).filter(Boolean).pop() : "Workspace"}
              </Button>
              {scope ? (
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => {
                    if (folder) setCreating(true);
                    else void chooseFolder(true);
                  }}
                >
                  <Plus />
                  New skill
                </Button>
              ) : null}
            </div>
          </>
        }
        inspector={inspector}
        mobileInspectorOpen={mobileOpen}
        mobileInspectorTitle={selected?.name ?? "Skill details"}
        onMobileInspectorOpenChange={setMobileOpen}
      >
        {!scan ? (
          <Text size="meta" tone="muted" className="px-1 py-4">
            Scanning local skills…
          </Text>
        ) : visible.length === 0 ? (
          <EmptyState
            title="No skills found"
            line={
              folder
                ? "No matching skills in this workspace or your CLI home folders."
                : "Choose a workspace folder to include repo skills, or clear your search."
            }
          />
        ) : (
          visible.map((skill, idx) => (
            <HubEntryRow
              key={skill.id}
              id={skill.id}
              index={idx}
              name={skill.name}
              summary={skill.description || `Discovered in ${skill.skillFilePath}`}
              source={sourceLabel(skill.sourceKind)}
              meta={skill.providers.map((p) => p.label).join(" · ")}
              mark={markForEngine(skill.providers[0]?.id)}
              fallbackIcon="skill"
              active={selected?.id === skill.id}
              installed
              statusLabel="Discovered"
              onSelect={() => {
                setSelectedId(skill.id);
                setMobileOpen(true);
              }}
            />
          ))
        )}
      </HubRegistryLayout>

      {creating && folder && scope ? (
        <ProjectSkillDialog
          key={JSON.stringify([scope, folder])}
          workspace={folder}
          onClose={() => setCreating(false)}
          onCreate={async (draft) => {
            await skillsAndProjectAPI.createProjectSkill(scope, folder, draft);
            if (!mounted.current) return;
            setLocalRefresh((v) => v + 1);
            notify({ message: `Created ${draft.name} in this workspace.` });
          }}
        />
      ) : null}
    </>
  );
}
