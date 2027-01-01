import {
  repoWebUrl,
  shortRepoName,
  typedTeamKey,
  typedRepository,
} from "@misty/core/tasks/teamSource";
import type { TeamSetup, SpaceTeam } from "@misty/core/tasks/taskTypes";
import {
  ActionSheet,
  afterSheet,
  BottomSheet,
  Button,
  ButtonPair,
  ChoiceTile,
  ConfirmSheet,
  Field,
  GroupRow,
  Icon,
  projectIconNames,
  projectIcons,
  RowGroup,
  SectionHeading,
  SwitchRow,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  Archive,
  ArchiveRestore,
  Columns3,
  ExternalLink,
  FolderGit2,
  Pencil,
  Smile,
  Tag,
  Trash2,
  Unlink,
  UserPlus,
  Users,
} from "lucide-react-native";
import { useState } from "react";
import { Linking, ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { tasksApi, useTasks } from "@/state/taskStore";
import { PlaceRuleRow } from "@/features/account/permissions/PlaceRuleRow";
import type { Pages } from "@/app/shell/pages";
import { joinTeam, saveTeam, TeamPage, useTeamChanges } from "./TeamPage";

/** How a team is set up. */
export function TeamScreen({ route, navigation }: NativeStackScreenProps<Pages, "Team">) {
  const { id } = route.params;
  const changes = useTeamChanges();
  return (
    <TeamPage id={id} title="Team" onBack={navigation.goBack} problem={changes.problem}>
      {(team, setup) => (
        <Settings team={team} setup={setup} changes={changes} navigation={navigation} />
      )}
    </TeamPage>
  );
}

function Settings({
  team,
  setup,
  changes,
  navigation,
}: { team: SpaceTeam; setup?: TeamSetup; changes: ReturnType<typeof useTeamChanges> } & Pick<
  NativeStackScreenProps<Pages, "Team">,
  "navigation"
>) {
  const { bottom } = useSafeAreaInsets();
  const { doing, run, change, arrange } = changes;
  const [editing, setEditing] = useState(false);
  const [choosing, setChoosing] = useState(false);
  const [linking, setLinking] = useState<"menu" | "edit">();
  const [deleting, setDeleting] = useState(false);
  const manage = team.can_manage;
  const page = repoWebUrl(team.repository_url ?? "");
  const icon = setup?.icon ?? "";
  return (
    <>
      <ScrollView
        className="flex-1"
        contentContainerClassName="w-full max-w-3xl self-center gap-3 pt-3"
        contentContainerStyle={{ paddingBottom: bottom + 18 }}
      >
        <RowGroup note={team.description || undefined}>
          <GroupRow
            icon={Pencil}
            label={team.name}
            line={`Tasks start with ${team.key}, such as ${team.key}-123`}
            acts
            disabled={!manage}
            onPress={manage ? () => setEditing(true) : undefined}
          />
          <GroupRow
            icon={projectIcons[icon] ?? Smile}
            label="Icon"
            value={icon ? "Change" : "Choose"}
            busy={doing === "icon"}
            disabled={!manage}
            onPress={manage ? () => setChoosing(true) : undefined}
          />
          <SwitchRow
            label="Show subtasks among tasks"
            on={setup?.include_subtasks ?? true}
            disabled={!manage}
            onChange={(include_subtasks) => void arrange("subtasks", team, { include_subtasks })}
          />
        </RowGroup>
        <RowGroup>
          {team.role ? null : (
            <GroupRow
              icon={UserPlus}
              label="Join team"
              acts
              busy={doing === "join"}
              onPress={() => void run("join", () => joinTeam(team))}
            />
          )}
          <GroupRow
            icon={Users}
            label="People"
            onPress={() => navigation.navigate("TeamPeople", { id: team.id })}
          />
          <GroupRow
            icon={Columns3}
            label="Workflow"
            line="Columns, fields and templates"
            onPress={() => navigation.navigate("TeamWorkflow", { id: team.id })}
          />
          <GroupRow
            icon={Tag}
            label="Labels"
            onPress={() => navigation.navigate("Labels", { spaceId: team.space_id })}
          />
          <PlaceRuleRow spaceId={team.space_id} kind="team" placeId={team.id} grouped={false} />
        </RowGroup>
        <View>
          <SectionHeading title="Repository" />
          <RowGroup>
            <GroupRow
              icon={FolderGit2}
              label={
                team.repository_url ? shortRepoName(team.repository_url) : "No repository linked"
              }
              line={
                team.repository_default_branch ? `On ${team.repository_default_branch}` : undefined
              }
              acts
              onPress={
                team.repository_url
                  ? () => setLinking("menu")
                  : manage
                    ? () => setLinking("edit")
                    : undefined
              }
              value={team.repository_url || !manage ? undefined : "Link"}
            />
          </RowGroup>
        </View>
        {manage ? (
          <RowGroup>
            <GroupRow
              icon={team.archived_at ? ArchiveRestore : Archive}
              label={team.archived_at ? "Bring back" : "Archive team"}
              acts
              busy={doing === "archive"}
              onPress={() =>
                void change("archive", team, { archived: !team.archived_at }).then(
                  (worked) => worked && !team.archived_at && navigation.goBack(),
                )
              }
            />
            <GroupRow
              icon={Trash2}
              label="Delete team"
              danger
              acts
              onPress={() => setDeleting(true)}
            />
          </RowGroup>
        ) : null}
      </ScrollView>
      <DetailsSheet team={team} open={editing} onClose={() => setEditing(false)} />
      <BottomSheet
        open={choosing}
        onClose={() => setChoosing(false)}
        title="Icon"
        footer={
          <ButtonPair className="px-3 pt-2">
            {[
              <Button
                key="none"
                size="lg"
                variant="quiet"
                label="No icon"
                disabled={!icon}
                onPress={() => {
                  setChoosing(false);
                  void arrange("icon", team, { icon: "" });
                }}
              />,
              <Button
                key="cancel"
                size="lg"
                variant="secondary"
                label="Cancel"
                onPress={() => setChoosing(false)}
              />,
            ]}
          </ButtonPair>
        }
      >
        <View
          accessibilityRole="radiogroup"
          accessibilityLabel="Team icon"
          className="flex-row flex-wrap justify-center px-3"
        >
          {projectIconNames.map((name) => (
            <ChoiceTile
              key={name}
              label={name}
              selected={name === icon}
              onPress={() => {
                setChoosing(false);
                void arrange("icon", team, { icon: name });
              }}
            >
              <Icon
                icon={projectIcons[name]!}
                color={name === icon ? "cream-bright" : "cream-muted"}
              />
            </ChoiceTile>
          ))}
        </View>
      </BottomSheet>
      <ActionSheet
        open={linking === "menu"}
        onClose={() => setLinking(undefined)}
        label="Repository"
        rows={[
          ...(page
            ? [
                {
                  label: "Open its page",
                  icon: ExternalLink,
                  onPress: () => void Linking.openURL(page),
                },
              ]
            : []),
          ...(manage
            ? [
                {
                  label: "Link another",
                  icon: Pencil,
                  onPress: () => afterSheet(() => setLinking("edit")),
                },
                {
                  label: "Unlink",
                  icon: Unlink,
                  danger: true,
                  onPress: () =>
                    void change("repository", team, {
                      repository_url: "",
                      repository_default_branch: "",
                    }),
                },
              ]
            : []),
        ]}
      />
      <RepositorySheet
        team={team}
        open={linking === "edit"}
        onClose={() => setLinking(undefined)}
      />
      <ConfirmSheet
        open={deleting}
        onClose={() => setDeleting(false)}
        title={`Delete ${team.name}?`}
        body="The team and every task in it go for good."
        confirm="Delete"
        danger
        onConfirm={async () => {
          await tasksApi.deleteTeam(team.space_id, team.id);
          const { scope, show, load } = useTasks.getState();
          if (scope === team.id) show(team.space_id);
          navigation.goBack();
          useTasks.setState(({ teams, tasks }) => ({
            teams: teams.filter((item) => item.id !== team.id),
            tasks: tasks.filter((task) => task.team_id !== team.id),
          }));
          void load();
        }}
      />
    </>
  );
}

function DetailsSheet({
  team,
  open,
  onClose,
}: {
  team: SpaceTeam;
  open: boolean;
  onClose: () => void;
}) {
  const [draft, setDraft] = useState({ name: "", key: "", description: "" });
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setDraft({ name: team.name, key: team.key, description: team.description });
  }
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title="Name and key"
      confirm="Save"
      disabled={!draft.name.trim() || !draft.key}
      onConfirm={() =>
        saveTeam(team, {
          name: draft.name.trim(),
          description: draft.description.trim(),
          ...(draft.key === team.key ? {} : { key: draft.key }),
        })
      }
    >
      <Field
        label="Name"
        value={draft.name}
        onChangeText={(name) => setDraft({ ...draft, name })}
        maxLength={80}
      />
      <Field
        label="Key"
        hint={`Starts every task’s key, such as ${draft.key || team.key}-123`}
        value={draft.key}
        onChangeText={(key) => setDraft({ ...draft, key: typedTeamKey(key) })}
        maxLength={5}
        autoCapitalize="characters"
        autoCorrect={false}
      />
      <Field
        multiline
        label="Description"
        value={draft.description}
        onChangeText={(description) => setDraft({ ...draft, description })}
        placeholder="Add a description for this team…"
        maxLength={4000}
      />
    </ConfirmSheet>
  );
}

function RepositorySheet({
  team,
  open,
  onClose,
}: {
  team: SpaceTeam;
  open: boolean;
  onClose: () => void;
}) {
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
        await saveTeam(team, { repository_url: url, repository_default_branch: "" });
      }}
    >
      <Field
        autoFocus
        label="Repository"
        hint="owner/repo on GitHub, or a Git address"
        value={typed}
        onChangeText={setTyped}
        placeholder="owner/repo"
        autoCapitalize="none"
        autoCorrect={false}
        keyboardType="url"
      />
    </ConfirmSheet>
  );
}
