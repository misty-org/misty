import { FileDiff } from "lucide-react";
import { ChoiceGroup, TabStrip } from "@misty-ui/desktop";
import type { ForgePullRequest } from "@/features/agents/projectRepository";
import { PrStateIcon } from "./ForgeVisuals";

export type PrDetailTab = "overview" | "files" | "guide";
export function OpenRequestTabs({
  visibleTabs,
  activePr,
  detailTab,
  selectPr,
  closeTab,
  setDetailTab,
  guides,
}: {
  visibleTabs: ForgePullRequest[];
  activePr: ForgePullRequest;
  detailTab: PrDetailTab;
  selectPr(number: number): void;
  closeTab(number: number): void;
  setDetailTab(tab: PrDetailTab): void;
  guides: boolean;
}) {
  return (
    <TabStrip
      compact
      label="Open pull requests"
      active={String(activePr.number)}
      tabs={visibleTabs.map((tab) => ({
        id: String(tab.number),
        label: `#${tab.number}`,
        full: `#${tab.number} ${tab.title}`,
        icon: <PrStateIcon state={tab.state} isDraft={tab.isDraft} />,
        closeLabel: visibleTabs.length > 1 ? `Close #${tab.number}` : undefined,
      }))}
      onSelect={(id) => selectPr(Number(id))}
      onClose={(id) => closeTab(Number(id))}
      end={
        <ChoiceGroup<PrDetailTab>
          size="sm"
          label="Pull request view"
          value={detailTab}
          onChange={setDetailTab}
          options={[
            { value: "overview", label: "Overview" },
            {
              value: "files",
              icon: FileDiff,
              label: activePr.changedFiles ? `Files (${activePr.changedFiles})` : "Files",
            },
            ...(guides ? [{ value: "guide" as const, label: "Guide" }] : []),
          ]}
        />
      }
    />
  );
}
