import { typedRepository } from "@misty/core/tasks/teamSource";
import {
  Button,
  ButtonPair,
  ChoiceGroup,
  Field,
  FormBody,
  Notice,
  PageHeader,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useChats } from "@/state/chatStore";
import { tasksApi, useTasks } from "@/state/taskStore";
import type { Pages } from "@/app/shell/pages";

type Source = "blank" | "github" | "url";
const sources: { value: Source; label: string }[] = [
  { value: "blank", label: "Blank" },
  { value: "github", label: "GitHub" },
  { value: "url", label: "Git URL" },
];

/** Makes a team in the open Space, on its own or for a repository. */
export function NewTeamScreen({ navigation }: NativeStackScreenProps<Pages, "NewTeam">) {
  const spaceId = useChats((state) => state.spaceId);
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
      const team = await tasksApi.createTeam(spaceId, {
        name: called,
        description: description.trim() || undefined,
        repository_url: found?.url,
      });
      await useTasks.getState().load();
      useTasks.getState().show(team.id);
      navigation.popToTop();
    });
  };
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="New team" onBack={navigation.goBack} />
      <FormBody
        contentStyle={{ paddingTop: 14, paddingBottom: 18, gap: 16 }}
        footClassName="px-3"
        foot={
          <>
            {problem ? <Notice tone="error" message={problem} /> : null}
            <ButtonPair>
              <Button
                size="lg"
                variant="quiet"
                label="Cancel"
                disabled={Boolean(doing)}
                onPress={navigation.goBack}
              />
              <Button
                size="lg"
                variant="primary"
                label="Create"
                busy={Boolean(doing)}
                disabled={!ready}
                onPress={create}
              />
            </ButtonPair>
          </>
        }
      >
        <View className="px-3">
          <ChoiceGroup label="Start from" value={source} options={sources} onChange={setSource} />
        </View>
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
        <View className="px-3">
          <Field
            label="Name"
            value={name}
            onChangeText={setName}
            placeholder={found?.name || "Storefront"}
            maxLength={80}
          />
        </View>
        <View className="px-3">
          <Field
            multiline
            label="Description (optional)"
            value={description}
            onChangeText={setDescription}
            maxLength={4000}
          />
        </View>
      </FormBody>
    </View>
  );
}
