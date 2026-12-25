import { repoWebUrl, shortRepoName, typedProjectKey, typedRepository } from "@misty/work/tasks/project_source";
import type { ProjectSetup, SpaceProject } from "@misty/work/tasks/task_types";
import { ActionSheet, afterSheet, BottomSheet, Button, ButtonPair, ChoiceTile, ConfirmSheet, Field, GroupRow, Icon, projectIconNames, projectIcons, RowGroup, SectionHeading, SwitchRow } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Archive, ArchiveRestore, Columns3, ExternalLink, FolderGit2, Pencil, Smile, Tag, Trash2, Unlink, Users } from "lucide-react-native";
import { useState } from "react";
import { Linking, ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { tasksApi, useTasks } from "@/model/task_store";
import type { Pages } from "@/shell/pages";
import { ProjectPage, saveProject, useProjectChanges } from "./ProjectPage";

/** How a project is set up. */
export function ProjectScreen({ route, navigation }: NativeStackScreenProps<Pages, "Project">) {
  const { id } = route.params;
  const changes = useProjectChanges();
  return (
    <ProjectPage id={id} title="Project" onBack={navigation.goBack} problem={changes.problem}>
      {(project, setup) => <Settings project={project} setup={setup} changes={changes} navigation={navigation} />}
    </ProjectPage>
  );
}

function Settings({ project, setup, changes, navigation }: { project: SpaceProject; setup?: ProjectSetup; changes: ReturnType<typeof useProjectChanges> } & Pick<NativeStackScreenProps<Pages, "Project">, "navigation">) {
  const { bottom } = useSafeAreaInsets();
  const { doing, change, arrange } = changes;
  const [editing, setEditing] = useState(false);
  const [choosing, setChoosing] = useState(false);
  const [linking, setLinking] = useState<"menu" | "edit">();
  const [deleting, setDeleting] = useState(false);
  const manage = project.can_manage;
  const page = repoWebUrl(project.repository_url ?? "");
  const icon = setup?.icon ?? "";
  return (
    <>
      <ScrollView className="flex-1" contentContainerClassName="w-full max-w-3xl self-center gap-3 pt-3" contentContainerStyle={{ paddingBottom: bottom + 18 }}>
        <RowGroup note={project.description || undefined}>
          <GroupRow icon={Pencil} label={project.name} line={`Tasks start with ${project.key}, such as ${project.key}-123`} acts disabled={!manage} onPress={manage ? () => setEditing(true) : undefined} />
          <GroupRow icon={projectIcons[icon] ?? Smile} label="Icon" value={icon ? "Change" : "Choose"} busy={doing === "icon"} disabled={!manage} onPress={manage ? () => setChoosing(true) : undefined} />
          <SwitchRow label="Show subtasks among tasks" on={setup?.include_subtasks ?? true} disabled={!manage} onChange={(include_subtasks) => void arrange("subtasks", project, { include_subtasks })} />
        </RowGroup>
        <RowGroup>
          <GroupRow icon={Users} label="People" onPress={() => navigation.navigate("ProjectPeople", { id: project.id })} />
          <GroupRow icon={Columns3} label="Workflow" line="Columns, fields and templates" onPress={() => navigation.navigate("ProjectWorkflow", { id: project.id })} />
          <GroupRow icon={Tag} label="Labels" onPress={() => navigation.navigate("Labels", { spaceId: project.space_id })} />
        </RowGroup>
        <View>
          <SectionHeading title="Repository" />
          <RowGroup>
            <GroupRow
              icon={FolderGit2}
              label={project.repository_url ? shortRepoName(project.repository_url) : "No repository linked"}
              line={project.repository_default_branch ? `On ${project.repository_default_branch}` : undefined}
              acts
              onPress={project.repository_url ? () => setLinking("menu") : manage ? () => setLinking("edit") : undefined}
              value={project.repository_url || !manage ? undefined : "Link"}
            />
          </RowGroup>
        </View>
        {manage ? (
          <RowGroup>
            <GroupRow
              icon={project.archived_at ? ArchiveRestore : Archive}
              label={project.archived_at ? "Bring back" : "Archive project"}
              acts
              busy={doing === "archive"}
              onPress={() => void change("archive", project, { archived: !project.archived_at }).then((worked) => worked && !project.archived_at && navigation.goBack())}
            />
            <GroupRow icon={Trash2} label="Delete project" danger acts onPress={() => setDeleting(true)} />
          </RowGroup>
        ) : null}
      </ScrollView>
      <DetailsSheet project={project} open={editing} onClose={() => setEditing(false)} />
      <BottomSheet open={choosing} onClose={() => setChoosing(false)} title="Icon" footer={<ButtonPair className="px-3 pt-2">{[
        <Button key="none" size="lg" variant="quiet" label="No icon" disabled={!icon} onPress={() => { setChoosing(false); void arrange("icon", project, { icon: "" }); }} />,
        <Button key="cancel" size="lg" variant="secondary" label="Cancel" onPress={() => setChoosing(false)} />,
      ]}</ButtonPair>}>
        <View accessibilityRole="radiogroup" accessibilityLabel="Project icon" className="flex-row flex-wrap justify-center px-3">
          {projectIconNames.map((name) => (
            <ChoiceTile key={name} label={name} selected={name === icon} onPress={() => { setChoosing(false); void arrange("icon", project, { icon: name }); }}>
              <Icon icon={projectIcons[name]!} color={name === icon ? "cream-bright" : "cream-muted"} />
            </ChoiceTile>
          ))}
        </View>
      </BottomSheet>
      <ActionSheet
        open={linking === "menu"}
        onClose={() => setLinking(undefined)}
        label="Repository"
        rows={[
          ...(page ? [{ label: "Open its page", icon: ExternalLink, onPress: () => void Linking.openURL(page) }] : []),
          ...(manage
            ? [
                { label: "Link another", icon: Pencil, onPress: () => afterSheet(() => setLinking("edit")) },
                { label: "Unlink", icon: Unlink, danger: true, onPress: () => void change("repository", project, { repository_url: "", repository_default_branch: "" }) },
              ]
            : []),
        ]}
      />
      <RepositorySheet project={project} open={linking === "edit"} onClose={() => setLinking(undefined)} />
      <ConfirmSheet
        open={deleting}
        onClose={() => setDeleting(false)}
        title={`Delete ${project.name}?`}
        body="The project and every task in it go for good."
        confirm="Delete"
        danger
        onConfirm={async () => {
          await tasksApi.deleteProject(project.space_id, project.id);
          const { scope, show, load } = useTasks.getState();
          if (scope === project.id) show("mine");
          navigation.goBack();
          useTasks.setState(({ projects, tasks }) => ({ projects: projects.filter((item) => item.id !== project.id), tasks: tasks.filter((task) => task.project_id !== project.id) }));
          void load();
        }}
      />
    </>
  );
}

function DetailsSheet({ project, open, onClose }: { project: SpaceProject; open: boolean; onClose: () => void }) {
  const [draft, setDraft] = useState({ name: "", key: "", description: "" });
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setDraft({ name: project.name, key: project.key, description: project.description });
  }
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title="Name and key"
      confirm="Save"
      disabled={!draft.name.trim() || !draft.key}
      onConfirm={() => saveProject(project, { name: draft.name.trim(), description: draft.description.trim(), ...(draft.key === project.key ? {} : { key: draft.key }) })}
    >
      <Field label="Name" value={draft.name} onChangeText={(name) => setDraft({ ...draft, name })} maxLength={80} />
      <Field label="Key" hint={`Starts every task’s key, such as ${draft.key || project.key}-123`} value={draft.key} onChangeText={(key) => setDraft({ ...draft, key: typedProjectKey(key) })} maxLength={5} autoCapitalize="characters" autoCorrect={false} />
      <Field multiline label="Description" value={draft.description} onChangeText={(description) => setDraft({ ...draft, description })} placeholder="Add a description for this project…" maxLength={4000} />
    </ConfirmSheet>
  );
}

function RepositorySheet({ project, open, onClose }: { project: SpaceProject; open: boolean; onClose: () => void }) {
  const [typed, setTyped] = useState("");
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setTyped("");
  }
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title="Link a repository"
      confirm="Link"
      disabled={!typed.trim()}
      onConfirm={async () => {
        const { url, problem } = typedRepository(/[:]/.test(typed) ? "url" : "github", typed);
        if (problem) throw new Error(problem);
        await saveProject(project, { repository_url: url, repository_default_branch: "" });
      }}
    >
      <Field autoFocus label="Repository" hint="owner/repo on GitHub, or a Git address" value={typed} onChangeText={setTyped} placeholder="owner/repo" autoCapitalize="none" autoCorrect={false} keyboardType="url" />
    </ConfirmSheet>
  );
}
