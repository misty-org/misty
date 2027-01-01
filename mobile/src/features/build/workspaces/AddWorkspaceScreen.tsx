import {
  Button,
  ButtonPair,
  ChoiceGroup,
  EmptyState,
  Field,
  FormBody,
  GroupRow,
  Notice,
  PageHeader,
  RowGroup,
  SectionHeading,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Monitor } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useChats } from "@/state/chatStore";
import { askWorkspaces } from "@/state/workspaceStore";
import { useComputerPick } from "@/app/shell/ComputerPick";
import type { Pages } from "@/app/shell/pages";
import { PlacePicker, placeOf, type Trail } from "./PlacePicker";

type How = "folder" | "clone";

/** Opens a computer's folder as a workspace of the open Space, or clones a repository to it. */
export function AddWorkspaceScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "AddWorkspace">) {
  const { computer, line, choose, sheet } = useComputerPick(route.params?.computerId);
  const [how, setHow] = useState<How>("folder");
  const [url, setUrl] = useState("");
  const [trail, setTrail] = useState<Trail>([]);
  const { doing, problem, run } = useDoing();
  const place = placeOf(trail);
  const issue = route.params?.issue;
  const space = useChats((state) => state.spaceId) || undefined;
  const add = () =>
    void run("add", async () => {
      if (!computer || !place) return;
      const { workspace } =
        how === "clone"
          ? await askWorkspaces(computer.id, "workspaces.clone", {
              url: url.trim(),
              place,
              issue,
              space,
            })
          : await askWorkspaces(computer.id, "workspaces.add", { place, issue, space });
      navigation.replace("Workspace", { id: workspace.id });
    });
  const folder = trail.at(-1)?.name;
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Add a workspace" line={issue?.name} onBack={navigation.goBack} />
      {computer ? (
        <FormBody
          contentStyle={{ paddingBottom: 18, gap: 14 }}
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
                  label={how === "clone" ? "Clone" : folder ? `Open ${folder}` : "Open"}
                  busy={Boolean(doing)}
                  disabled={!computer.online || !place || (how === "clone" && !url.trim())}
                  onPress={add}
                />
              </ButtonPair>
            </>
          }
        >
          <View className="gap-3 pt-3">
            <RowGroup>
              <GroupRow icon={Monitor} label="Computer" value={line} onPress={choose} />
            </RowGroup>
            <View className="px-3">
              <ChoiceGroup
                label="How to add it"
                value={how}
                options={[
                  { value: "folder", label: "Open a folder" },
                  { value: "clone", label: "Clone a repository" },
                ]}
                onChange={setHow}
              />
            </View>
          </View>
          {how === "clone" ? (
            <View className="px-3">
              <Field
                label="Repository address"
                hint={`${computer.name} clones it with the Git sign-in it already has.`}
                value={url}
                onChangeText={setUrl}
                autoCapitalize="none"
                autoCorrect={false}
                keyboardType="url"
                returnKeyType="done"
              />
            </View>
          ) : null}
          <View>
            <SectionHeading title={how === "clone" ? "Put it in" : "Folder"} />
            <PlacePicker computer={computer} trail={trail} onChange={setTrail} />
          </View>
        </FormBody>
      ) : (
        <EmptyState title="Sign in to Misty on a computer first" />
      )}
      {sheet(() => setTrail([]))}
    </View>
  );
}
