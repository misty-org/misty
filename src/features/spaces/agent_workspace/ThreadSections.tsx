// Adapted from SidebarThreadGroup and threadGroups.ts in T3 Code.
// MIT © 2026 T3 Tools Inc., 3230a8a3.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { HomeSection, ThreadShelf, useNow } from "@misty/ui";
import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { isWaiting, type HubThreadRow } from "./hub_live";
import { groupThreadsByProject, type ThreadFolders } from "./thread_folders";
import { clusterThreads, displayThreadState, type ThreadSection } from "./thread_shelves";

const folds = createDeviceSettingMap<boolean>({
  scope: "threads.organizer-folds.v1",
  normalize: (value) => (typeof value === "boolean" ? value : undefined),
  limit: 200,
});

// The server has no group IDs. The digest separates identical labels across
// owners and avoids writing names to the device preference cache.
async function foldKey(scope: string, section: ThreadSection, group: string | undefined) {
  const area = section === "pinned" ? "active" : section;
  const bytes = new TextEncoder().encode(JSON.stringify([scope, area, group]));
  const hash = await crypto.subtle.digest("SHA-256", bytes);
  return Array.from(new Uint8Array(hash), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function Fold({
  scopeKey,
  section,
  group,
  project,
  rows,
  hint,
  temporary,
  children,
}: {
  scopeKey?: string;
  section: ThreadSection;
  group?: string;
  project?: { id: string; preview: number };
  rows: readonly HubThreadRow[];
  hint?: string;
  temporary: boolean;
  children: ReactNode;
}) {
  const now = useNow();
  const projectId = project?.id;
  const initial = temporary || section === "pinned" || section === "active";
  const [key, setKey] = useState<string>();
  const [local, setLocal] = useState<boolean>();
  const latest = useRef<boolean | undefined>(undefined);
  const saved = folds.useEntry(key);
  useEffect(() => {
    if (!scopeKey || temporary || !globalThis.crypto?.subtle) return;
    let live = true;
    void foldKey(
      projectId ? JSON.stringify([scopeKey, "project", projectId]) : scopeKey,
      section,
      projectId ? undefined : group,
    )
      .then((id) => {
        if (!live) return;
        if (latest.current !== undefined)
          folds.set(id, latest.current === initial ? undefined : latest.current);
        setKey(id);
      })
      .catch(() => {
        /* Keep this view usable on hosts without local hashing. */
      });
    return () => {
      live = false;
    };
  }, [scopeKey, section, group, initial, temporary, projectId]);
  return (
    <ThreadShelf
      title={group ?? "Working"}
      kind={project ? "project" : group ? "group" : "working"}
      previewCount={temporary ? undefined : project?.preview}
      count={rows.length}
      {...displayThreadState(rows, now, true)}
      wakeHint={hint}
      open={key ? (saved ?? initial) : (local ?? initial)}
      onOpenChange={(next) => {
        if (key) folds.set(key, next === initial ? undefined : next);
        else {
          latest.current = next;
          setLocal(next);
        }
      }}
    >
      {children}
    </ThreadShelf>
  );
}

export function ThreadSections({
  section,
  title,
  rows,
  scopeKey,
  grouped,
  folders,
  searching,
  focused,
  renderRow,
  wakeHint,
}: {
  section: ThreadSection;
  title: string;
  rows: readonly HubThreadRow[];
  scopeKey?: string;
  grouped: boolean;
  folders?: ThreadFolders;
  searching: boolean;
  focused: boolean;
  renderRow: (row: HubThreadRow, sharedWake: boolean, project?: boolean) => ReactNode;
  wakeHint: (row: HubThreadRow) => string | undefined;
}) {
  if (section === "working") {
    const temporary = searching || focused;
    return (
      <Fold
        key={String(temporary)}
        scopeKey={scopeKey}
        section={section}
        rows={rows}
        temporary={temporary}
      >
        {rows.map((row) => renderRow(row, false))}
      </Fold>
    );
  }
  const { projects, unfiled } = groupThreadsByProject(
    rows,
    section === "active" ? folders : undefined,
    grouped,
  );
  return (
    <HomeSection
      title={title}
      count={rows.length}
      attention={section === "active" && rows.some(isWaiting)}
    >
      <div className="flex min-w-0 flex-col gap-0.5">
        {Array.from(projects, ([id, project]) => (
          <Fold
            key={JSON.stringify(["project", id, searching])}
            scopeKey={scopeKey}
            section={section}
            group={project.name}
            project={{ id, preview: project.preview }}
            rows={project.rows}
            temporary={searching}
          >
            {project.rows.map((row) => renderRow(row, false, true))}
          </Fold>
        ))}
        {clusterThreads(unfiled, section, grouped).map(({ group, members }) => {
          if (!group) return renderRow(members[0], false);
          const firstWake = section === "snoozed" ? wakeHint(members[0]) : undefined;
          const shared =
            firstWake &&
            members.every(
              (row) =>
                row.snoozed_until === members[0].snoozed_until && wakeHint(row) === firstWake,
            )
              ? firstWake
              : undefined;
          return (
            <Fold
              key={JSON.stringify([group, searching])}
              scopeKey={scopeKey}
              section={section}
              group={group}
              rows={members}
              temporary={searching}
              hint={shared}
            >
              {members.map((row) => renderRow(row, !!shared))}
            </Fold>
          );
        })}
      </div>
    </HomeSection>
  );
}
