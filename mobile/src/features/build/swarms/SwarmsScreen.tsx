import { listSwarms } from "@misty/agent-kit/build/swarms";
import { EmptyState, GroupRow, RowGroup, StateMark } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ScrollView } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useBuild } from "@/state/buildFollow";
import { AskedPage } from "@/features/build/repository/AskedPage";
import { useComputerPick } from "@/app/shell/ComputerPick";
import type { Pages } from "@/app/shell/pages";
import { swarmLine, swarmMark } from "./swarmWords";

/** Every swarm on a computer, the pinned ones and those that need the person first. */
export function SwarmsScreen({ route, navigation }: NativeStackScreenProps<Pages, "Swarms">) {
  const { computer, line, choose, sheet } = useComputerPick(route.params?.computerId);
  const { bottom } = useSafeAreaInsets();
  const asked = useBuild(computer, "swarms", "list", (host) => listSwarms(host));
  return (
    <>
      <AskedPage
        title="Swarms"
        line={line}
        onBack={navigation.goBack}
        onPress={choose}
        label="Reading the swarms"
        computer={computer}
        nowhere="None of your computers has Misty yet"
        asked={asked}
      >
        {(swarms) => (
          <ScrollView
            className="flex-1"
            contentContainerClassName="w-full max-w-3xl self-center gap-4 pt-2"
            contentContainerStyle={{ paddingBottom: bottom + 18, flexGrow: 1 }}
          >
            {swarms.length ? (
              <RowGroup>
                {[...swarms]
                  .sort(
                    (a, b) =>
                      Number(b.pinned) - Number(a.pinned) ||
                      Number(b.needs_you > 0) - Number(a.needs_you > 0) ||
                      b.created_at - a.created_at,
                  )
                  .map((swarm) => (
                    <GroupRow
                      key={swarm.id}
                      face={<StateMark state={swarmMark(swarm)} />}
                      label={swarm.title || "Swarm"}
                      line={swarmLine(swarm)}
                      lines={2}
                      onPress={() =>
                        navigation.navigate("Swarm", {
                          computerId: computer?.id ?? "",
                          swarmId: swarm.id,
                        })
                      }
                    />
                  ))}
              </RowGroup>
            ) : (
              <EmptyState
                title="No swarms yet"
                line="A swarm is several chats that share one job. Start one on the computer, from a chat’s menu."
              />
            )}
          </ScrollView>
        )}
      </AskedPage>
      {sheet()}
    </>
  );
}
