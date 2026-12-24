import { relativeTime } from "@misty/work/git/forge_words";
import type { ProjectGitBranchInfo } from "@misty/work/project/project_access";
import { ActionSheet, Badge, EmptyState, GroupRow, IconButton, RowGroup, SearchField, SectionHeading } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ArrowRightLeft, GitBranch, GitMerge, ListOrdered, Pencil, Plus, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { ScrollView } from "react-native";
import type { Pages } from "@/shell/pages";
import { GitPage } from "./GitPage";
import { NameSheet } from "./NameSheet";
import { useProjectRead } from "./project_reads";
import { useGit } from "./use_git";

type Step = { do: "menu" | "rename" | "from" | "into" | "onto"; branch: ProjectGitBranchInfo } | { do: "new" };

export function BranchesScreen({ route, navigation }: NativeStackScreenProps<Pages, "GitBranches">) {
  const { project } = route.params;
  const git = useGit(project);
  const read = useProjectRead(project, "branches", (access) => access.gitBranches());
  const [query, setQuery] = useState("");
  const [step, setStep] = useState<Step>();
  const [held, setHeld] = useState<ProjectGitBranchInfo>();
  if (step && "branch" in step && step.branch !== held) setHeld(step.branch);
  const close = () => setStep(undefined);
  const words = query.trim().toLowerCase();
  const all = read.answer?.branches ?? [];
  const found = all.filter((branch) => branch.name.toLowerCase().includes(words));
  const local = found.filter((branch) => !branch.remote);
  const remote = found.filter((branch) => branch.remote);
  const current = read.answer?.current;
  const others = all.filter((branch) => !branch.remote && branch.name !== held?.name);

  const switchTo = (name: string) =>
    void git.run(async (access) => { await access.gitSwitchBranch(name, false); return { said: `Switched to ${name}.` }; }, { name: "switch", changesFiles: true });
  const create = (name: string, start: string, checkout: boolean) => ({
    work: async (access: Parameters<Parameters<typeof git.run>[0]>[0]) => { await access.gitBranchCreate(name, start || null, checkout); return { said: `Created branch ${name}.` }; },
    options: { name: "create", changesFiles: checkout },
  });
  const checkOut = (branch: ProjectGitBranchInfo) => {
    if (all.some((each) => !each.remote && each.name === branch.localName)) return switchTo(branch.localName);
    const { work, options } = create(branch.localName, branch.name, true);
    void git.run(work, options);
  };
  const row = (branch: ProjectGitBranchInfo) => (
    <GroupRow
      key={branch.name}
      icon={GitBranch}
      label={branch.name}
      lines={2}
      line={[branch.upstream && `Tracks ${branch.upstream}`, branch.committedAt && relativeTime(new Date(branch.committedAt * 1000).toISOString())].filter(Boolean).join(" · ") || undefined}
      end={branch.current ? <Badge label="Current" tone="blue" /> : branch.occupied ? <Badge label="In another worktree" /> : undefined}
      spoken={branch.current ? "Current" : branch.occupied ? "In another worktree" : undefined}
      acts
      disabled={Boolean(git.busy)}
      onPress={() => setStep({ do: "menu", branch })}
    />
  );
  return (
    <GitPage project={project} git={git} title="Branches" label="Reading the branches" reading={read} actions={<IconButton label="New branch" icon={Plus} onPress={() => setStep({ do: "new" })} />}>
      <SearchField label="Find a branch" value={query} onChangeText={setQuery} className="mx-3 mt-2" />
      <ScrollView className="flex-1" contentContainerClassName="pb-10" keyboardShouldPersistTaps="handled">
        {local.length ? <><SectionHeading title="On this computer" count={local.length} /><RowGroup>{local.map(row)}</RowGroup></> : null}
        {remote.length ? <><SectionHeading title="On remotes" count={remote.length} /><RowGroup>{remote.map(row)}</RowGroup></> : null}
        {found.length ? null : <EmptyState title={words ? "No branch has this name" : "No branches yet"} />}
      </ScrollView>
      <ActionSheet
        open={step?.do === "menu"}
        onClose={close}
        label={held?.name ?? "Branch"}
        rows={
          !held
            ? []
            : held.remote
              ? [
                  { label: "Check out", icon: ArrowRightLeft, onPress: () => checkOut(held) },
                  { label: `Merge into ${current ?? "this branch"}`, icon: GitMerge, onPress: () => git.ask({ preview: { kind: "merge", source: held.name } }) },
                  { label: `Rebase ${current ?? "this branch"} onto it`, icon: ListOrdered, onPress: () => navigation.navigate("GitRebase", { project, onto: held.name }) },
                  { label: "New branch from it", icon: Plus, onPress: () => setStep({ do: "from", branch: held }) },
                ]
              : [
                  ...(held.current || held.occupied ? [] : [{ label: "Switch to it", icon: ArrowRightLeft, onPress: () => switchTo(held.name) }]),
                  ...(held.current
                    ? []
                    : [
                        { label: `Merge into ${current ?? "this branch"}`, icon: GitMerge, onPress: () => git.ask({ preview: { kind: "merge" as const, source: held.name } }) },
                        { label: `Rebase ${current ?? "this branch"} onto it`, icon: ListOrdered, onPress: () => navigation.navigate("GitRebase", { project, onto: held.name }) },
                      ]),
                  ...(others.length
                    ? [
                        { label: "Merge it into another", icon: GitMerge, onPress: () => setStep({ do: "into", branch: held }) },
                        { label: "Rebase it onto another", icon: ListOrdered, onPress: () => setStep({ do: "onto", branch: held }) },
                      ]
                    : []),
                  { label: "New branch from it", icon: Plus, onPress: () => setStep({ do: "from", branch: held }) },
                  { label: "Rename", icon: Pencil, onPress: () => setStep({ do: "rename", branch: held }) },
                  ...(held.current || held.occupied ? [] : [{ label: "Delete", icon: Trash2, danger: true, onPress: () => git.ask({ preview: { kind: "deleteBranch" as const, name: held.name } }) }]),
                ]
        }
      />
      <ActionSheet
        open={step?.do === "into" || step?.do === "onto"}
        onClose={close}
        label={step?.do === "into" ? `Merge ${held?.name} into` : `Rebase ${held?.name} onto`}
        rows={others.map((branch) => ({
          label: branch.name,
          icon: GitBranch,
          onPress: () => {
            if (!held) return;
            if (step?.do === "into") git.ask({ preview: { kind: "merge", source: held.name, into: branch.name } });
            else navigation.navigate("GitRebase", { project, onto: branch.name, branch: held.name });
          },
        }))}
      />
      <NameSheet
        open={step?.do === "new" || step?.do === "from"}
        onClose={close}
        title="New branch"
        confirm="Create branch"
        fields={[{ name: "name", label: "Branch name" }, { name: "from", label: "From", hint: "A branch, tag or commit. Left empty, it starts where you are.", value: step?.do === "from" ? step.branch.name : "", optional: true }]}
        toggle={{ label: "Switch to it", on: true }}
        onConfirm={({ name, from }, on) => {
          const { work, options } = create(name, from, on);
          return git.runOrThrow(work, options);
        }}
      />
      <NameSheet
        open={step?.do === "rename"}
        onClose={close}
        title={`Rename ${held?.name ?? "branch"}`}
        confirm="Continue"
        fields={[{ name: "name", label: "New name", value: held?.name }]}
        onConfirm={({ name }) => held && git.ask({ preview: { kind: "renameBranch", oldName: held.name, newName: name } })}
      />
    </GitPage>
  );
}
