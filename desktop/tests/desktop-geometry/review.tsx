import { useState, type ComponentProps } from "react";
import { createRoot } from "react-dom/client";
import { File, Plus } from "lucide-react";
import {
  UsageDashboard,
  type UsageDashboardOptions,
  TrackerInbox,
  type TrackerState,
  CombinedDiffViewer,
  type PRLineNote,
  IconButton,
  TabStrip,
  TooltipProvider,
} from "@misty-ui/desktop";
import "./shell.css";

const names = ["src/very/long/directory/main.ts", "src/other.ts"];
const files = names.map((path) => ({
  path,
  added: 2,
  removed: 1,
  patch: [
    `diff --git a/${path} b/${path}`,
    `--- a/${path}`,
    `+++ b/${path}`,
    "@@ -12,2 +17,3 @@",
    "-const x = 1;",
    "+const x = 2;",
    "+const y = 3;",
    " run();",
    "",
  ].join("\n"),
}));

function Fixture() {
  const [layout, setLayout] =
    useState<ComponentProps<typeof CombinedDiffViewer>["layout"]>("unified");
  const [progress, setProgress] = useState(new Map(names.map((name) => [name, false])));
  const [comments, setComments] = useState<PRLineNote[]>([]);
  return (
    <section className="flex h-screen min-w-0 flex-col overflow-hidden">
      <CombinedDiffViewer
        layout={layout}
        onLayoutChange={setLayout}
        files={files}
        review={{
          label: "fixture/repo #1",
          files: progress,
          comments,
          onComment: async (draft) => {
            setComments((list) => [...list, { ...draft, id: "1", author: "Reviewer" }]);
          },
          onViewedChange: async (path, viewed) => {
            setProgress((prev) => new Map(prev).set(path, viewed));
            return true;
          },
        }}
      />
    </section>
  );
}

function InboxFixture() {
  const [filter, setFilter] = useState<TrackerState>("open");
  const [selected, setSelected] = useState("");
  return (
    <section className="flex h-screen min-w-0 flex-col overflow-hidden p-4">
      <TrackerInbox
        source="prs"
        savedViews={{ views: [], persist: () => {} }}
        pending={0}
        problems={[]}
        filter={filter}
        onFilter={setFilter}
        onRetry={() => {}}
        onOpen={(target) => setSelected(target.projectId + " " + target.number)}
        onProject={() => {}}
        projects={[
          {
            repository: "github.com/org/repo",
            project: "VeryLong".repeat(24),
            projectId: "blue",
            viewer: "you",
            items: Array.from({ length: 30 }, (_, index) => ({
              number: index + 1,
              title: "Título " + (index + 1) + " " + "Feature".repeat(30),
              author: "author",
              url: "https://github.com/org/repo/pull/" + (index + 1),
              state: "open",
              isDraft: false,
              labels: ["bug"],
              people: ["you"],
              headBranch: "main",
              createdAt: "2026-02-01",
              updatedAt: "2026-02-02",
            })),
          },
        ]}
      />
      <output>{selected}</output>
    </section>
  );
}
function UsageFixture() {
  const [options, setOptions] = useState<UsageDashboardOptions>({
    metric: "tokens",
    windowDays: 7,
    hiddenProviders: [],
    overrides: {},
  });
  const periods = Array.from({ length: 7 }, (_, i) => "2026-12-0" + (i + 1));
  const model = "long-name-of-provider-model-for-a-narrow-viewport";
  const provider = "codex";
  return (
    <UsageDashboard
      providers={[]}
      onClose={() => {}}
      display="used"
      options={options}
      onChange={setOptions}
      onRefresh={() => {}}
      report={{
        periods,
        providers: [provider],
        priced: new Set(periods),
        missing: new Set(),
        byPeriod: new Map(
          periods.map((day) => [
            day,
            { byProvider: new Map([[provider, { totalTokens: 555, costUsd: 1 }]]) },
          ]),
        ),
        totals: {
          totalTokens: 3885,
          costUsd: 7,
          records: 7,
          costQuality: { cacheSavingsUsd: 0 },
          models: [
            {
              provider,
              model,
              totalTokens: 3885,
              costUsd: 7,
              records: 7,
              unpricedRecords: 0,
              unpricedTokens: 0,
              tokens: {
                uncachedInputTokens: 3000,
                cachedInputTokens: 500,
                cacheCreationTokens: 200,
                outputTokens: 185,
                reasoningTokens: 40,
              },
            },
          ],
        },
      }}
    />
  );
}

function CompactTabs({ label, names }: { label: string; names: string[] }) {
  const [active, setActive] = useState(names[names.length - 1]!);
  return (
    <TabStrip
      compact
      label={label}
      active={active}
      tabs={names.map((name) => ({
        id: name,
        label: name,
        icon: <File />,
        closeLabel: "Close " + name,
      }))}
      onSelect={setActive}
      onClose={() => {}}
      after={
        <IconButton label={"Add to " + label}>
          <Plus />
        </IconButton>
      }
    />
  );
}

function TabsFixture() {
  return (
    <TooltipProvider>
      <CompactTabs label="Few" names={["a.ts", "main.tsx", "very_long_name_".repeat(6) + ".ts"]} />
      <CompactTabs
        label="Many"
        names={Array.from({ length: 14 }, (_, index) => "module_" + index + ".tsx")}
      />
    </TooltipProvider>
  );
}

const root = document.getElementById("root")!;
createRoot(root).render(
  root.hasAttribute("data-tabs") ? (
    <TabsFixture />
  ) : root.hasAttribute("data-usage") ? (
    <UsageFixture />
  ) : root.hasAttribute("data-inbox") ? (
    <InboxFixture />
  ) : (
    <Fixture />
  ),
);
