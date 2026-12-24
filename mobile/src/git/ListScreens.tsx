import { relativeTime } from "@misty/work/git/forge_words";
import type { ProjectGitRemoteInfo, ProjectGitStashEntry, ProjectGitTagInfo } from "@misty/work/project/project_access";
import { ActionSheet, Badge, EmptyState, GroupRow, IconButton, RowGroup } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Archive, ArrowDownToLine, ArrowUpFromLine, Check, CloudDownload, GitCommitHorizontal, Globe, Pencil, Plus, Tag, Trash2, TriangleAlert } from "lucide-react-native";
import { useState } from "react";
import { ScrollView } from "react-native";
import type { Pages } from "@/shell/pages";
import { GitPage } from "./GitPage";
import { NameSheet } from "./NameSheet";
import { useProjectRead } from "./project_reads";
import { useGit } from "./use_git";

/** The row a menu was opened for. The sheet keeps it while it leaves. */
function usePicked<Item>() {
  const [picked, setPicked] = useState<{ item: Item; step: string }>();
  const [held, setHeld] = useState<Item>();
  return {
    item: picked?.item ?? held,
    step: picked?.step,
    pick: (item: Item, step = "menu") => {
      setHeld(item);
      setPicked({ item, step });
    },
    close: () => setPicked(undefined),
  };
}

export function StashesScreen({ route }: NativeStackScreenProps<Pages, "GitStashes">) {
  const { project } = route.params;
  const git = useGit(project);
  const read = useProjectRead(project, "stashes", (access) => access.gitStashList());
  const [saving, setSaving] = useState(false);
  const { item, step, pick, close } = usePicked<ProjectGitStashEntry>();
  const apply = (stash: ProjectGitStashEntry, pop: boolean) =>
    void git.run(
      async (access) => {
        const result = await access.gitStashApply(stash.index, pop, stash.oid);
        if (result.conflictedFiles.length) return { said: "The stash conflicts with your files. Resolve them in Changes. The stash stays in the list.", result };
        return { said: pop ? "Applied the stash and took it off the list." : "Applied the stash.", result };
      },
      { name: "stash", changesFiles: true },
    );
  return (
    <GitPage project={project} git={git} title="Stashes" label="Reading the stashes" reading={read} actions={<IconButton label="Stash changes" icon={Plus} disabled={Boolean(git.busy)} onPress={() => setSaving(true)} />}>
      <ScrollView contentContainerClassName="grow pt-3 pb-10">
        {read.answer?.length ? (
          <RowGroup>
            {read.answer.map((stash) => (
              <GroupRow key={stash.oid} acts icon={Archive} label={stash.message || `stash@{${stash.index}}`} line={stash.dateIso ? relativeTime(stash.dateIso) : undefined} disabled={Boolean(git.busy)} onPress={() => pick(stash)} />
            ))}
          </RowGroup>
        ) : (
          <EmptyState title="No stashes" line="A stash puts your changes aside, so you can bring them back later." action={{ label: "Stash changes", onPress: () => setSaving(true) }} />
        )}
      </ScrollView>
      <ActionSheet
        open={step === "menu"}
        onClose={close}
        label={item?.message || "Stash"}
        rows={
          item
            ? [
                { label: "Apply", detail: "Keeps the stash", icon: ArrowDownToLine, onPress: () => apply(item, false) },
                { label: "Pop", detail: "Takes it off the list", icon: Check, onPress: () => apply(item, true) },
                { label: "Drop", icon: Trash2, danger: true, onPress: () => git.ask({ preview: { kind: "dropStash", index: item.index } }) },
              ]
            : []
        }
      />
      <NameSheet
        open={saving}
        onClose={() => setSaving(false)}
        title="Stash changes"
        confirm="Stash"
        fields={[{ name: "message", label: "Message", optional: true }]}
        toggle={{ label: "Include new files", on: true }}
        onConfirm={({ message }, untracked) => git.runOrThrow(async (access) => { await access.gitStashSave(message || null, untracked); return { said: "Stashed your changes." }; }, { changesFiles: true })}
      />
    </GitPage>
  );
}

export function TagsScreen({ route, navigation }: NativeStackScreenProps<Pages, "GitTags">) {
  const { project } = route.params;
  const git = useGit(project);
  const read = useProjectRead(project, "tags", async (access) => {
    const [tags, remotes] = await Promise.all([access.gitTagsList(), access.gitRemotesList()]);
    return { tags, remotes };
  });
  const [making, setMaking] = useState(false);
  const { item, step, pick, close } = usePicked<ProjectGitTagInfo>();
  return (
    <GitPage project={project} git={git} title="Tags" label="Reading the tags" reading={read} actions={<IconButton label="New tag" icon={Plus} onPress={() => setMaking(true)} />}>
      <ScrollView contentContainerClassName="grow pt-3 pb-10">
        {read.answer?.tags.length ? (
          <RowGroup>
            {read.answer.tags.map((tag) => (
              <GroupRow key={tag.name} acts icon={Tag} label={tag.name} lines={2} line={[tag.message || tag.targetOid.slice(0, 7), tag.dateIso && relativeTime(tag.dateIso)].filter(Boolean).join(" · ")} end={tag.annotated ? <Badge label="Annotated" tone="violet" /> : undefined} disabled={Boolean(git.busy)} onPress={() => pick(tag)} />
            ))}
          </RowGroup>
        ) : (
          <EmptyState title="No tags in this repository" action={{ label: "New tag", onPress: () => setMaking(true) }} />
        )}
      </ScrollView>
      <ActionSheet
        open={step === "menu"}
        onClose={close}
        label={item?.name ?? "Tag"}
        rows={
          item
            ? [
                { label: "Show its commit", icon: GitCommitHorizontal, onPress: () => navigation.navigate("ProjectCommit", { project, sha: item.targetOid }) },
                ...(read.answer?.remotes ?? []).map(({ name }) => ({
                  label: `Push to ${name}`,
                  icon: ArrowUpFromLine,
                  onPress: () => void git.run(async (access) => ({ said: (await access.gitTagPush(item.name, name)).outcome ?? `Pushed tag ${item.name}.` }), { name: "push" }),
                })),
                { label: "Delete", icon: Trash2, danger: true, onPress: () => git.ask({ preview: { kind: "deleteTag", name: item.name } }) },
              ]
            : []
        }
      />
      <NameSheet
        open={making}
        onClose={() => setMaking(false)}
        title="New tag"
        confirm="Create tag"
        fields={[
          { name: "name", label: "Tag name" },
          { name: "target", label: "Commit", hint: "Left empty, it is where you are.", optional: true },
          { name: "message", label: "Message", hint: "Left empty, it is a lightweight tag.", optional: true },
        ]}
        onConfirm={({ name, target, message }) => git.runOrThrow(async (access) => { await access.gitTagCreate(name, target || null, message || null); return { said: `Created tag ${name}.` }; })}
      />
    </GitPage>
  );
}

export function RemotesScreen({ route }: NativeStackScreenProps<Pages, "GitRemotes">) {
  const { project } = route.params;
  const git = useGit(project);
  const read = useProjectRead(project, "remotes", async (access) => {
    const [remotes, branches] = await Promise.all([access.gitRemotesList(), access.gitBranches()]);
    return { remotes, branch: branches.current };
  });
  const [adding, setAdding] = useState(false);
  const { item, step, pick, close } = usePicked<ProjectGitRemoteInfo>();
  return (
    <GitPage project={project} git={git} title="Remotes" label="Reading the remotes" reading={read} actions={<IconButton label="Add remote" icon={Plus} onPress={() => setAdding(true)} />}>
      <ScrollView contentContainerClassName="grow pt-3 pb-10">
        {read.answer?.remotes.length ? (
          <RowGroup>
            {read.answer.remotes.map((remote) => <GroupRow key={remote.name} acts icon={Globe} label={remote.name} line={remote.fetchUrl || remote.pushUrl} disabled={Boolean(git.busy)} onPress={() => pick(remote)} />)}
          </RowGroup>
        ) : (
          <EmptyState title="No remotes" line="A remote is where this repository is shared, such as on GitHub." action={{ label: "Add remote", onPress: () => setAdding(true) }} />
        )}
      </ScrollView>
      <ActionSheet
        open={step === "menu"}
        onClose={close}
        label={item?.name ?? "Remote"}
        rows={
          item
            ? [
                { label: "Fetch", icon: CloudDownload, onPress: () => void git.run(async (access) => { await access.gitFetch(item.name, true); return { said: `Fetched ${item.name}.` }; }, { name: "fetch" }) },
                { label: "Rename", icon: Pencil, onPress: () => pick(item, "rename") },
                { label: "Force push this branch", icon: TriangleAlert, danger: true, onPress: () => git.ask({ preview: { kind: "forcePush", remote: item.name, branch: read.answer?.branch } }) },
                { label: "Remove", icon: Trash2, danger: true, onPress: () => git.ask({ preview: { kind: "removeRemote", name: item.name } }) },
              ]
            : []
        }
      />
      <NameSheet
        open={adding}
        onClose={() => setAdding(false)}
        title="Add remote"
        confirm="Add remote"
        fields={[{ name: "name", label: "Name", hint: "Such as upstream." }, { name: "url", label: "Address" }]}
        onConfirm={({ name, url }) => git.runOrThrow(async (access) => { await access.gitRemoteAdd(name, url); return { said: `Added remote ${name}.` }; })}
      />
      <NameSheet
        open={step === "rename"}
        onClose={close}
        title={`Rename ${item?.name ?? "remote"}`}
        confirm="Rename"
        fields={[{ name: "name", label: "New name", value: item?.name }]}
        onConfirm={({ name }) => item && git.runOrThrow(async (access) => { await access.gitRemoteRename(item.name, name); return { said: `Renamed ${item.name} to ${name}.` }; })}
      />
    </GitPage>
  );
}
