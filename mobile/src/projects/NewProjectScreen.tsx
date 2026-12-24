import { createGettingStarted } from "@misty/work/tasks/getting_started";
import { typedRepository } from "@misty/work/tasks/project_source";
import { ActionSheet, Button, ButtonPair, ChoiceGroup, Field, FormBody, GroupRow, Notice, PageHeader, RowGroup } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { UsersRound } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { me, useChats } from "@/model/chat_store";
import { tasksApi, useTasks } from "@/model/task_store";
import type { Pages } from "@/shell/pages";

type Source = "blank" | "github" | "url";
const sources: { value: Source; label: string }[] = [
  { value: "blank", label: "Blank" },
  { value: "github", label: "GitHub" },
  { value: "url", label: "Git URL" },
];

/** Makes a project, on its own or for a repository. */
export function NewProjectScreen({ navigation }: NativeStackScreenProps<Pages, "NewProject">) {
  const { spaces, spaceId: here } = useChats();
  const [spaceId, setSpaceId] = useState(here || (spaces[0]?.id ?? ""));
  const [placing, setPlacing] = useState(false);
  const [source, setSource] = useState<Source>("blank");
  const [typed, setTyped] = useState("");
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [tried, setTried] = useState(false);
  const { doing, problem, run } = useDoing();
  const found = source === "blank" ? undefined : typedRepository(source, typed);
  const wrong = typed.trim() ? found?.problem : undefined;
  const called = name.trim() || (found?.name ?? "");
  const ready = Boolean(spaceId && called && (!found || found.url));
  const create = () => {
    setTried(true);
    if (!ready || found?.problem) return;
    void run("create", async () => {
      const first = !useTasks.getState().projects.some((project) => project.space_id === spaceId);
      const project = await tasksApi.createProject(spaceId, { name: called, description: description.trim() || undefined, repository_url: found?.url });
      // The project is there even when the tasks that show the way around couldn't be added.
      const started = first ? await createGettingStarted(tasksApi, spaceId, project.id, { assignee: me }).then((made) => (useTasks.getState().setStarted(project.id, made), true), () => false) : true;
      await useTasks.getState().load();
      if (!started) useTasks.setState({ problem: "The getting-started tasks couldn’t be added." });
      useTasks.getState().show(project.id);
      navigation.popToTop();
    });
  };
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="New project" onBack={navigation.goBack} />
      <FormBody
        contentStyle={{ paddingTop: 14, paddingBottom: 18, gap: 16 }}
        footClassName="px-3"
        foot={
          <>
            {problem ? <Notice tone="error" message={problem} /> : null}
            <ButtonPair>
              <Button size="lg" variant="quiet" label="Cancel" disabled={Boolean(doing)} onPress={navigation.goBack} />
              <Button size="lg" variant="primary" label="Create" busy={Boolean(doing)} disabled={!ready} onPress={create} />
            </ButtonPair>
          </>
        }
      >
        <View className="px-3"><ChoiceGroup label="Start from" value={source} options={sources} onChange={setSource} /></View>
        {found ? (
          <View className="px-3">
            <Field
              label={source === "github" ? "GitHub repository" : "Git URL"}
              value={typed}
              onChangeText={(next) => {
                setTyped(next);
                setTried(false);
              }}
              placeholder={source === "github" ? "owner/repo" : "https://github.com/org/repo.git"}
              error={tried ? wrong : undefined}
              autoCapitalize="none"
              autoCorrect={false}
              keyboardType="url"
            />
          </View>
        ) : null}
        <View className="px-3"><Field label="Name" value={name} onChangeText={setName} placeholder={found?.name || "Storefront"} maxLength={80} /></View>
        <View className="px-3"><Field multiline label="Description (optional)" value={description} onChangeText={setDescription} maxLength={4000} /></View>
        {spaces.length > 1 ? (
          <RowGroup note="You can add people from this Space to it afterwards.">
            <GroupRow icon={UsersRound} label="Space" value={spaces.find((space) => space.id === spaceId)?.name} onPress={() => setPlacing(true)} />
          </RowGroup>
        ) : null}
      </FormBody>
      <ActionSheet open={placing} onClose={() => setPlacing(false)} label="Space" rows={spaces.map((space) => ({ label: space.name, selected: space.id === spaceId, onPress: () => setSpaceId(space.id) }))} />
    </View>
  );
}
