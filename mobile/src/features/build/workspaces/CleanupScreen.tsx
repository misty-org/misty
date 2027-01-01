import type {
  CleanedUp,
  CleanupAction,
  CleanupItem,
  MaintainedWorkspace,
  MaintenanceReport,
} from "@misty/core/workspaces/workspaceRequests";
import {
  BottomSheet,
  Button,
  ButtonPair,
  ChoiceGroup,
  ConfirmSheet,
  EmptyState,
  IconButton,
  Notice,
  OptionRow,
  SearchField,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { RefreshCw } from "lucide-react-native";
import { useMemo, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useAsked, useDoing } from "@/state/asked";
import { useChats } from "@/state/chatStore";
import { useStore } from "@/state/store";
import { askWorkspaces, useWorkspaceList } from "@/state/workspaceStore";
import { AskedPage } from "@/features/build/repository/AskedPage";
import type { Pages, PagesNavigation } from "@/app/shell/pages";

type Filter = "all" | "warnings" | "idle";
const actions: Record<CleanupAction, string> = {
  "remove-worktree": "Remove linked worktree",
  archive: "Archive workspace",
  "prune-stale": "Prune stale worktree registration",
};
const statuses: Record<CleanedUp["status"], string> = {
  done: "Cleaned up",
  kept: "Kept",
  failed: "Failed",
  cancelled: "Cancelled",
};
const rank: Record<CleanedUp["status"], number> = { failed: 0, kept: 1, cancelled: 2, done: 3 };
const tones = { done: "default", kept: "waiting", failed: "failed", cancelled: "muted" } as const;

/** The open Space's workspaces and worktrees on a computer that can go, and why the others can't. The computer checks each again before it acts. */
export function CleanupScreen({ route, navigation }: NativeStackScreenProps<Pages, "Cleanup">) {
  const computer = useStore((state) =>
    state.computers.find((item) => item.id === route.params.computerId),
  );
  const space = useChats((state) => state.spaceId);
  const spaces = useWorkspaceList((state) => state.spaces);
  const asked = useAsked(computer?.online ? computer.id : undefined, "workspaces.list", {
    maintenance: true,
    space,
  });
  const report = asked.answer?.maintenance;
  const old = asked.answer && !report;
  // A computer reports on all it has.
  const here = useMemo(
    () =>
      report && {
        ...report,
        workspaces: report.workspaces.filter(({ id }) => (spaces[id] ?? space) === space),
      },
    [report, space, spaces],
  );
  return (
    <AskedPage
      title="Clean up workspaces"
      line={computer?.name}
      onBack={navigation.goBack}
      label="Looking at each workspace"
      computer={computer}
      nowhere="This computer isn’t yours anymore"
      asked={{
        ...asked,
        answer: here,
        problem: old ? "Update Misty on that computer to do this." : asked.problem,
      }}
      actions={
        <IconButton
          label="Look again"
          icon={RefreshCw}
          disabled={asked.loading}
          onPress={() => void asked.reload()}
        />
      }
    >
      {(report) =>
        computer ? (
          <Report
            report={report}
            computerId={computer.id}
            name={computer.name}
            reading={asked.loading}
            reload={asked.reload}
            navigation={navigation}
          />
        ) : null
      }
    </AskedPage>
  );
}

const count = (n: number, word: string) => `${n} ${n === 1 ? word : `${word}s`}`;

function Report({
  report,
  computerId,
  name,
  reading,
  reload,
  navigation,
}: {
  report: MaintenanceReport;
  computerId: string;
  name: string;
  reading: boolean;
  reload: () => Promise<unknown>;
  navigation: PagesNavigation;
}) {
  const { workspaces, stale } = report;
  const { bottom } = useSafeAreaInsets();
  const [filter, setFilter] = useState<Filter>("all");
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<readonly string[]>([]);
  const [asking, setAsking] = useState(false);
  const [cleaned, setCleaned] = useState<CleanedUp[]>();
  const [shows, setShows] = useState(false);
  const { doing, problem, run } = useDoing();
  const search = query.trim().toLowerCase();
  const matches = (...words: string[]) => words.some((word) => word.toLowerCase().includes(search));
  const warned = workspaces.filter((item) => item.warnings);
  const idle = workspaces.filter((item) => item.idle).sort((a, b) => a.last - b.last);
  const rows = (filter === "all" ? workspaces : filter === "warnings" ? warned : idle).filter(
    (item) => matches(item.name, item.details, item.warnings),
  );
  const gone = filter === "all" ? stale.filter((item) => matches(item.name)) : [];
  // One that can't go anymore isn't picked either, whatever was tapped before.
  const items: CleanupItem[] = [
    ...workspaces.flatMap(({ id, action, seen }) =>
      action && picked.includes(id) ? [{ id, action, seen }] : [],
    ),
    ...stale.flatMap(({ id }) =>
      picked.includes(id) ? [{ id, action: "prune-stale" as const }] : [],
    ),
  ];
  const pick = (id: string) =>
    setPicked(picked.includes(id) ? picked.filter((item) => item !== id) : [...picked, id]);
  const some = (list: MaintainedWorkspace[], word: string) =>
    list.length ? [`${list.length} ${word}`] : [];
  const summary = [
    count(workspaces.length, "workspace"),
    ...some(
      workspaces.filter((item) => item.worktree),
      "with linked worktrees",
    ),
    ...some(
      workspaces.filter((item) => item.changed),
      "with Git changes",
    ),
    ...some(
      workspaces.filter((item) => item.running),
      "with sessions",
    ),
    ...some(
      workspaces.filter((item) => item.unknown),
      "couldn’t be checked",
    ),
  ].join(" · ");
  const clean = () =>
    void run("clean", async () => {
      const answer = await askWorkspaces(computerId, "workspaces.change", {
        workspace: "",
        change: { cleanUp: items },
      });
      setCleaned([...(answer.cleaned ?? [])].sort((a, b) => rank[a.status] - rank[b.status]));
      setShows(true);
      setPicked([]);
      await reload();
    });
  const kept = cleaned?.filter((item) => item.status !== "done").length ?? 0;
  return (
    <>
      <ScrollView
        className="flex-1"
        keyboardShouldPersistTaps="handled"
        contentContainerClassName="pt-3"
        contentContainerStyle={{ paddingBottom: 18 }}
      >
        <View className="gap-3 px-3">
          {problem ? <Notice tone="error" message={problem} /> : null}
          <SearchField label="Search workspaces" value={query} onChangeText={setQuery} />
          <ChoiceGroup
            label="Show"
            value={filter}
            onChange={setFilter}
            options={[
              { value: "all", label: "All", count: workspaces.length },
              { value: "warnings", label: "Warnings", count: warned.length },
              { value: "idle", label: "Idle 30d", count: idle.length },
            ]}
          />
          <Text size="meta" tone="muted" className="px-1">
            {summary}
          </Text>
        </View>
        <View className="pt-2">
          {rows.map((item) => {
            const line = [item.details, item.action && actions[item.action]]
              .filter(Boolean)
              .join(" · ");
            return item.action ? (
              <OptionRow
                key={item.id}
                many
                selected={picked.includes(item.id)}
                label={item.name}
                line={[line, item.warnings].filter(Boolean).join("\n")}
                disabled={Boolean(doing)}
                onPress={() => pick(item.id)}
              />
            ) : (
              <OptionRow
                key={item.id}
                label={item.name}
                line={[line, item.warnings].filter(Boolean).join("\n")}
                detail="Kept"
                disabled={item.archived}
                onPress={() => navigation.push("Workspace", { id: item.id })}
              />
            );
          })}
        </View>
        {gone.length ? (
          <View className="pt-2">
            <SectionHeading title="Stale worktree registrations" count={gone.length} />
            {gone.map((item) => (
              <OptionRow
                key={item.id}
                many
                selected={picked.includes(item.id)}
                label={item.name}
                line="Missing folder · Prune registration"
                disabled={Boolean(doing)}
                onPress={() => pick(item.id)}
              />
            ))}
          </View>
        ) : null}
        {rows.length || gone.length ? (
          <Text size="meta" tone="muted" className="px-4 pt-3">
            Git counts use what the computer already fetched, without ignored files and submodules.
            Shared folders can appear in more than one workspace.
          </Text>
        ) : (
          <EmptyState
            title={
              search
                ? "No workspaces match"
                : filter === "idle"
                  ? "No workspace was idle for 30 days"
                  : filter === "warnings"
                    ? "No warnings"
                    : "No workspaces yet"
            }
          />
        )}
      </ScrollView>
      {items.length || doing ? (
        <View
          className="border-t-[0.5px] border-charcoal-border px-3 pt-3"
          style={{ paddingBottom: bottom + 9 }}
        >
          <ButtonPair>
            <Button
              size="lg"
              variant="quiet"
              label="Clear"
              disabled={Boolean(doing)}
              onPress={() => setPicked([])}
            />
            <Button
              size="lg"
              variant="danger"
              label={`Clean up ${items.length}`}
              busy={Boolean(doing)}
              disabled={reading || !items.length}
              onPress={() => setAsking(true)}
            />
          </ButtonPair>
        </View>
      ) : null}
      <ConfirmSheet
        open={asking}
        onClose={() => setAsking(false)}
        title={`Clean up ${count(items.length, "item")}?`}
        body={`${name} checks each again right before. Workspaces with changes, active sessions or open ports are kept. A removed worktree’s folder is deleted. Its branch stays.`}
        confirm="Clean up"
        danger
        // It can take a while, so the page shows it and not the sheet.
        onConfirm={clean}
      >
        <View className="gap-1.5">
          {items.map((item) => (
            <View key={item.id}>
              <Text weight="medium">
                {[...workspaces, ...stale].find((each) => each.id === item.id)?.name}
              </Text>
              <Text size="meta" tone="muted">
                {actions[item.action]}
              </Text>
            </View>
          ))}
        </View>
      </ConfirmSheet>
      <BottomSheet
        open={shows}
        onClose={() => setShows(false)}
        title={kept ? `${count(kept, "item")} kept` : "Cleaned up"}
        footer={
          <Button
            size="lg"
            variant="secondary"
            label="Done"
            className="mx-3 mt-3"
            onPress={() => setShows(false)}
          />
        }
      >
        <View className="gap-3 px-4">
          {cleaned?.map((item) => (
            <View key={`${item.action} ${item.id}`} className="flex-row items-start gap-3">
              <View className="min-w-0 flex-1">
                <Text weight="medium">{item.name}</Text>
                <Text size="meta" tone="muted">
                  {item.reason ?? actions[item.action]}
                </Text>
              </View>
              <Text size="meta" tone={tones[item.status]}>
                {statuses[item.status]}
              </Text>
            </View>
          ))}
        </View>
      </BottomSheet>
    </>
  );
}
