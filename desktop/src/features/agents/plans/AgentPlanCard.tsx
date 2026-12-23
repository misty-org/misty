import { useState } from "react";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import {
  buildProposedPlanMarkdownFilename,
  structuredPlanMarkdown,
} from "@misty/work/plans/proposed_plan";
import { exportPlan } from "./export_plan";
import { Play, Pencil, MessageSquare, X } from "lucide-react";
import { ActionBar, PlanExportActions, Text } from "@misty/ui";
import { ErrorNotice } from "@/features/agents/conversations/ErrorNotice";
import { StatusRow, StatusTable } from "@/features/agents/progress/StatusTable";
import { AgentPlanEditor } from "./AgentPlanEditor";
import { PlanRiskTag } from "./PlanRiskTag";
import { useCollaborationStore } from "./store";
import type { AgentPlan, AgentPlanVersion } from "@misty/work/plans/plan_types";

export function AgentPlanCard({
  plan,
  history = [],
  working,
  onRun,
  onKeepPlanning,
}: {
  plan: AgentPlan;
  history?: AgentPlanVersion[];
  working: boolean;
  onRun(prompt: string): void;
  onKeepPlanning(): void;
}) {
  const [editing, setEditing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const payload = plan.plan;
  const markdown = structuredPlanMarkdown(payload);
  const earlier = history.filter((item) => item.id !== plan.id);
  const act = async (action: () => Promise<void>) => {
    setBusy(true);
    setError("");
    try {
      await action();
    } catch (failure) {
      setError(
        failure instanceof Error ? failure.message : "Misty couldn't update the plan. Try again.",
      );
    } finally {
      setBusy(false);
    }
  };
  if (editing)
    return (
      <AgentPlanEditor
        plan={plan}
        onCancel={() => setEditing(false)}
        onSaved={() => setEditing(false)}
      />
    );
  return (
    <section className="grid gap-2.5" aria-label={`Proposed plan: ${payload.title}`}>
      {payload.summary && (
        <Text as="p" wrap size="meta" tone="default" className="m-0 leading-normal">
          {payload.summary}
        </Text>
      )}
      <StatusTable
        label="Plan"
        head={
          <>
            <span>
              Plan: {payload.title}, version {plan.version}
              {plan.author === "user" ? ", edited by you" : ""}
            </span>
            <span>Risk</span>
          </>
        }
      >
        {payload.steps.map((step, index) => (
          <StatusRow
            key={step.id}
            state="plain"
            verb={index + 1}
            meta={<PlanRiskTag risk={step.risk} />}
            sub={
              step.detail ? (
                <details>
                  <summary>Details</summary>
                  <Text as="div" bare size="meta" tone="muted" className="mt-1.5">
                    <MistyMarkdown>{step.detail}</MistyMarkdown>
                  </Text>
                </details>
              ) : undefined
            }
          >
            {step.title}
          </StatusRow>
        ))}
      </StatusTable>
      {Boolean(payload.assumptions?.length) && (
        <PlanList title="Assumptions" items={payload.assumptions!} />
      )}
      {Boolean(payload.successCriteria?.length) && (
        <PlanList title="Done when" items={payload.successCriteria!} />
      )}
      {earlier.length > 0 && (
        <details>
          <Text as="summary" bare size="caption" tone="muted" className="cursor-pointer">
            {earlier.length === 1 ? "1 earlier version" : `${earlier.length} earlier versions`}
          </Text>
          <ul className="m-0 mt-1.5 grid list-none gap-1 p-0 text-caption">
            {earlier.map((item) => (
              <Text
                as="li"
                bare
                tone="default"
                key={item.id}
                className="flex flex-wrap gap-x-2 gap-y-1"
              >
                <span>Version {item.version}</span>
                <span>{item.title}</span>
                <Text as="small" bare tone="muted">
                  {item.author === "user" ? "Edited by you" : "Proposed"},{" "}
                  {item.state === "rejected" ? "dismissed" : item.state}
                </Text>
              </Text>
            ))}
          </ul>
        </details>
      )}
      <ErrorNotice message={error} onDismiss={() => setError("")} />
      <ActionBar
        label="Plan controls"
        items={[
          {
            id: "run",
            label: "Run plan",
            icon: Play,
            variant: "primary",
            priority: 4,
            disabled: busy || working,
            onSelect: () =>
              void act(async () => onRun(await useCollaborationStore.getState().approvePlan(plan))),
          },
          {
            id: "edit",
            label: "Edit",
            icon: Pencil,
            variant: "secondary",
            priority: 3,
            disabled: busy || working,
            onSelect: () => setEditing(true),
          },
          {
            id: "continue",
            label: "Keep planning",
            icon: MessageSquare,
            priority: 2,
            disabled: busy,
            onSelect: onKeepPlanning,
          },
          {
            id: "dismiss",
            label: "Dismiss",
            icon: X,
            priority: 1,
            disabled: busy || working,
            onSelect: () => void act(() => useCollaborationStore.getState().rejectPlan(plan)),
          },
        ]}
        end={
          <PlanExportActions
            markdown={markdown}
            onDownload={() => exportPlan(markdown)}
            filename={buildProposedPlanMarkdownFilename(markdown)}
            onSave={async (name) => {
              const { savePlanToWorkspace } = await import("./save_plan");
              await savePlanToWorkspace(plan.conversationId, name, markdown);
            }}
          />
        }
      />
    </section>
  );
}

function PlanList({ title, items }: { title: string; items: string[] }) {
  return (
    <div>
      <Text as="h4" bare size="caption" tone="muted" weight="medium" className="m-0 mb-1">
        {title}
      </Text>
      <Text as="div" bare size="meta" tone="default">
        <ul className="m-0 grid list-disc gap-0.5 pl-4">
          {items.map((item) => (
            <li key={item}>{item}</li>
          ))}
        </ul>
      </Text>
    </div>
  );
}
