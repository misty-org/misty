// Adapted from Orca components/skills/SkillsPage.tsx, 298e0587. MIT © 2026 Lovecast Inc.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ProjectSkillDialog, SkillCatalog, notify, type DiscoveredSkill } from "@misty/ui";
import { ENGINE_NAMES, OFFERED_ENGINES, type EngineId } from "@/features/engine-config/channels";
import { pickPaths } from "@/shared/lib/file_pick";
import { revealInSystem } from "@/shared/platform/open_external_link";
import {
  skillsAndProjectAPI,
  type SharedSkillEntry,
} from "@/features/agents/tools/skills_and_project_api";

export function catalogRows(results: { engine: EngineId; skills: SharedSkillEntry[] }[]) {
  const catalog = new Map<string, DiscoveredSkill>();
  for (const { engine, skills } of results)
    for (const skill of skills) {
      if (!skill.insert?.trim()) continue;
      const sourceKind =
        skill.scope === "project"
          ? "repo"
          : skill.scope === "user"
            ? "home"
            : skill.scope === "plugin"
              ? "plugin"
              : "bundled";
      const id = JSON.stringify([sourceKind, skill.path || engine, skill.name]);
      const row: DiscoveredSkill = catalog.get(id) ?? {
        id,
        sourceKind,
        skillFilePath: skill.path,
        updatedAt: skill.updatedAt,
        name: skill.name,
        description: skill.description,
        providers: [],
      };
      row.providers.push({ id: engine, label: ENGINE_NAMES[engine], insert: skill.insert.trim() });
      catalog.set(id, row);
    }
  return [...catalog.values()].sort((left, right) => left.name.localeCompare(right.name));
}

export function SkillsPage({ scope }: { scope?: string }) {
  return <ScopedSkillsPage key={scope} scope={scope} />;
}

function ScopedSkillsPage({ scope }: { scope?: string }) {
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const [creating, setCreating] = useState(false);
  const [folder, setFolder] = useState("");
  const [refresh, setRefresh] = useState(0);
  const [scan, setScan] = useState<{
    folder: string;
    skills: DiscoveredSkill[];
    failure?: string;
    revision: number;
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
        results.flatMap((result) => (result.status === "fulfilled" ? [result.value] : [])),
      );
      const failed = results.flatMap((result, index) =>
        result.status === "rejected" ? [ENGINE_NAMES[OFFERED_ENGINES[index]]] : [],
      );
      const failure = failed.length
        ? `Couldn't scan skills for ${failed.join(", ")}.${folder ? " Choose a folder already linked to this profile." : ""}`
        : undefined;
      setScan({ folder, skills, failure, revision: refresh });
    });
    return () => {
      current = false;
    };
  }, [folder, refresh]);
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
  const scoped = scan?.folder === folder ? scan : undefined;
  return (
    <>
      <SkillCatalog
        onNew={
          scope
            ? () => {
                if (folder) setCreating(true);
                else void chooseFolder(true);
              }
            : undefined
        }
        onReview={
          scope
            ? async (skill) => {
                if (skill.updatedAt === undefined || (!folder && skill.sourceKind === "repo"))
                  throw new Error();
                return skillsAndProjectAPI.reviewSkill(
                  scope,
                  skill.sourceKind === "repo" ? folder : null,
                  skill.skillFilePath,
                  skill.updatedAt,
                );
              }
            : undefined
        }
        key={folder}
        skills={scoped?.skills ?? []}
        busy={scoped?.revision !== refresh}
        error={scoped?.failure}
        workspace={folder}
        onChooseWorkspace={() => void chooseFolder()}
        onClearWorkspace={() => setFolder("")}
        onRefresh={() => setRefresh((value) => value + 1)}
        onReveal={(path) => {
          void revealInSystem(path).catch(
            () =>
              mounted.current &&
              notify({ tone: "error", message: "Couldn't reveal the skill file." }),
          );
        }}
      />
      {creating && scope && folder && (
        <ProjectSkillDialog
          key={JSON.stringify([scope, folder])}
          workspace={folder}
          onClose={() => setCreating(false)}
          onCreate={async (request) => {
            await skillsAndProjectAPI.createProjectSkill(scope, folder, request);
            if (!mounted.current) return;
            notify({ message: "Created " + request.name + " in this workspace." });
            setRefresh((value) => value + 1);
          }}
        />
      )}
    </>
  );
}
