import {
  formatCount,
  modelCost,
  modelFacts,
  usageSummary,
  type UsageChartMetric,
} from "@misty-ui/shared/usage";
import { askApp } from "@misty/agent-kit/host/appRequests";
import { limitProviderNames, type LimitProviderId } from "@misty/agent-kit/usage/providerUsage";
import { unpackReport, usagePeriods, type UsagePeriod } from "@misty/agent-kit/usage/usageRequests";
import {
  AgentLogo,
  Button,
  ChoiceGroup,
  EmptyState,
  GroupRow,
  Notice,
  Press,
  RowGroup,
  SectionHeading,
  SeriesDot,
  Text,
  UsageChart,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { useMemo, useState, type ReactNode } from "react";
import { RefreshControl, ScrollView, Share, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { askAgain, useAsked, useDoing } from "@/state/asked";
import type { Computer } from "@/state/types";
import { AskedPage } from "@/features/build/repository/AskedPage";
import { useComputerPick } from "@/app/shell/ComputerPick";
import type { Pages } from "@/app/shell/pages";
import { Limits } from "./Limits";

type Shown = "limits" | UsageChartMetric;
type PageProps = {
  computer: Computer | undefined;
  line?: string;
  choose: () => void;
  onBack: () => void;
  over: ReactNode;
};

const nameOf = (id: string) => limitProviderNames[id as LimitProviderId] ?? id;

/** How much of each agent's plan is left on a computer, and what its runs used. */
export function UsageScreen({ route, navigation }: NativeStackScreenProps<Pages, "Usage">) {
  const { computer, line, choose, sheet } = useComputerPick(route.params?.computerId);
  const [shown, setShown] = useState<Shown>("limits");
  const over = (
    <View className="px-3 pt-2">
      <ChoiceGroup
        label="What to show"
        value={shown}
        options={[
          { value: "limits", label: "Limits" },
          { value: "tokens", label: "Tokens" },
          { value: "cost", label: "Cost" },
        ]}
        onChange={setShown}
      />
    </View>
  );
  const page = { computer, line, choose, onBack: navigation.goBack, over };
  return (
    <>
      {shown === "limits" ? <LimitsPage {...page} /> : <HistoryPage {...page} metric={shown} />}
      {sheet()}
    </>
  );
}

function LimitsPage({ computer, line, choose, onBack, over }: PageProps) {
  const asked = useAsked(computer?.online ? computer.id : undefined, "usage.limits", {});
  const { doing, problem, run } = useDoing();
  const { bottom } = useSafeAreaInsets();
  const ask = (name: string, args: Parameters<typeof askApp<"usage.limits">>[2]) =>
    run(name, async () => {
      if (!computer) return;
      await askApp(computer.id, "usage.limits", args);
      await askAgain(computer.id, "usage.limits", {});
    });
  return (
    <AskedPage
      title="Usage"
      line={line}
      onPress={choose}
      onBack={onBack}
      over={over}
      label="Reading usage"
      computer={computer}
      nowhere="None of your computers has Misty yet"
      asked={asked}
      problem={problem}
    >
      {({ providers }) => (
        <ScrollView
          className="flex-1"
          contentContainerClassName="w-full max-w-3xl self-center gap-3 pt-3"
          contentContainerStyle={{ paddingBottom: bottom + 18 }}
          refreshControl={
            <RefreshControl
              refreshing={doing === "refresh"}
              onRefresh={() => void ask("refresh", { refresh: true })}
            />
          }
        >
          <Limits
            providers={providers}
            computer={computer?.name ?? "that computer"}
            doing={doing}
            onCheck={(check) => ask(check, { check })}
          />
        </ScrollView>
      )}
    </AskedPage>
  );
}

function HistoryPage({
  computer,
  line,
  choose,
  onBack,
  over,
  metric,
}: PageProps & { metric: UsageChartMetric }) {
  const [days, setDays] = useState<UsagePeriod>(7);
  const asked = useAsked(computer?.online ? computer.id : undefined, "usage.history", { days });
  const [hidden, setHidden] = useState<string[]>([]);
  const [opened, setOpened] = useState<string>();
  const [refreshing, setRefreshing] = useState(false);
  const { bottom } = useSafeAreaInsets();
  const packed = asked.answer?.report;
  const report = useMemo(() => packed && unpackReport(packed), [packed]);
  const visible = useMemo(
    () => report?.providers.filter((id) => !hidden.includes(id)) ?? [],
    [report, hidden],
  );
  const period = (
    <View className="gap-2">
      {over}
      <View className="px-3">
        <ChoiceGroup
          label="How far back"
          value={`${days}` as const}
          options={usagePeriods}
          onChange={(value) => setDays(Number(value) as UsagePeriod)}
        />
      </View>
    </View>
  );
  return (
    <AskedPage
      title="Usage"
      line={line}
      onPress={choose}
      onBack={onBack}
      over={period}
      label="Reading usage"
      computer={computer}
      nowhere="None of your computers has Misty yet"
      asked={asked}
    >
      {({ truncated }) => {
        if (!report) return null;
        const { models, priced, headline, beside, runs, savings, unpricedNote } = usageSummary(
          report,
          metric,
        );
        const shownModels = models.filter((model) => visible.includes(model.provider));
        return (
          <ScrollView
            className="flex-1"
            contentContainerClassName="w-full max-w-3xl self-center grow gap-4 pt-4"
            contentContainerStyle={{ paddingBottom: bottom + 18 }}
            refreshControl={
              <RefreshControl
                refreshing={refreshing}
                onRefresh={() => {
                  setRefreshing(true);
                  void asked.reload().finally(() => setRefreshing(false));
                }}
              />
            }
          >
            {truncated ? (
              <Notice
                message="Showing the latest 50,000 runs in the last 90 days."
                className="mx-3"
              />
            ) : null}
            {report.totals.records ? (
              <>
                <View className="gap-0.5 px-4">
                  <Text size="title" tone="bright" weight="semibold" className="tabular-nums">
                    {headline}
                  </Text>
                  <Text tone="muted" className="tabular-nums">
                    {beside}, {runs}
                  </Text>
                  {savings ? (
                    <Text size="meta" tone="done" className="tabular-nums">
                      {savings}
                    </Text>
                  ) : null}
                  {unpricedNote ? (
                    <Text size="meta" tone="muted">
                      {unpricedNote}
                    </Text>
                  ) : null}
                </View>
                {report.providers.length > 1 ? (
                  <View className="flex-row flex-wrap gap-1 px-3">
                    {report.providers.map((id, index) => {
                      const on = visible.includes(id);
                      return (
                        <Press
                          key={id}
                          scrolls
                          accessibilityRole="checkbox"
                          accessibilityLabel={nameOf(id)}
                          accessibilityState={{ checked: on }}
                          wash="rounded-lg bg-row-active"
                          className={`min-h-9 flex-row items-center gap-2 rounded-lg px-2.5 ${on ? "bg-row-hover" : "opacity-50"}`}
                          onPress={() =>
                            setHidden(on ? [...hidden, id] : hidden.filter((each) => each !== id))
                          }
                        >
                          <SeriesDot index={index} />
                          <Text size="meta">{nameOf(id)}</Text>
                        </Press>
                      );
                    })}
                  </View>
                ) : null}
                {visible.length && (metric === "tokens" || priced) ? (
                  <View className="px-4">
                    <UsageChart
                      key={days}
                      report={report}
                      providers={visible}
                      metric={metric}
                      label={nameOf}
                    />
                  </View>
                ) : null}
                {shownModels.length ? (
                  <View>
                    <SectionHeading title="Models" count={shownModels.length} />
                    <RowGroup>
                      {shownModels.map((model) => {
                        const key = `${model.provider}:${model.model}`;
                        const open = opened === key;
                        return (
                          <View key={key}>
                            <GroupRow
                              face={<AgentLogo agent={model.provider} />}
                              label={model.model}
                              line={`${formatCount(model.totalTokens)} tokens`}
                              value={modelCost(model)}
                              acts
                              spoken={open ? "Shows what went into it" : undefined}
                              onPress={() => setOpened(open ? undefined : key)}
                            />
                            {open ? (
                              <View className="flex-row flex-wrap gap-y-2 px-2.5 pt-1 pb-3">
                                {modelFacts(model).map(([name, value]) => (
                                  <View key={name} accessible className="w-1/2 pr-2">
                                    <Text size="meta" tone="muted">
                                      {name}
                                    </Text>
                                    <Text className="tabular-nums">{value}</Text>
                                  </View>
                                ))}
                              </View>
                            ) : null}
                          </View>
                        );
                      })}
                    </RowGroup>
                  </View>
                ) : null}
                <View className="flex-row items-center justify-between px-4">
                  <Text size="meta" tone="muted" className="min-w-0 flex-1">
                    Counts what Misty ran on {computer?.name ?? "that computer"}, in every Space.
                  </Text>
                  <Button
                    size="sm"
                    label="Share"
                    onPress={() => {
                      const lines = [
                        `Misty Usage (${days}d on ${computer?.name ?? "computer"})`,
                        `${headline} (${runs} runs)`,
                        ...shownModels
                          .slice(0, 5)
                          .map(
                            (m) =>
                              `- ${m.model}: ${formatCount(m.totalTokens)} tokens ${modelCost(m)}`,
                          ),
                      ];
                      void Share.share({ message: lines.join("\n") }).catch(() => undefined);
                    }}
                  />
                </View>
              </>
            ) : (
              <EmptyState title="Nothing was used on this computer in this time" />
            )}
          </ScrollView>
        );
      }}
    </AskedPage>
  );
}
