import { useEffect, useId, useState } from "react";
import { ChevronLeft, ChevronRight, GripVertical, Play, Plus, Square, Trash2 } from "lucide-react";
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import type * as Y from "yjs";
import {
  Button,
  EmptyState,
  IconButton,
  Input,
  Pressable,
  RowTools,
  Surface,
  Text,
  cn,
  notify,
  reorderIds,
  usePointerReorder,
} from "@misty-ui/desktop";
import { FLOWS_MAP, type CanvasFlow, type CanvasFlowStep } from "./whiteboardCodec";

const FLOW_ORIGIN = Symbol("whiteboard-flow");

export function useCanvasFlows(doc: Y.Doc): {
  flows: CanvasFlow[];
  upsertFlow(flow: CanvasFlow): void;
  deleteFlow(id: string): void;
} {
  const [flows, setFlows] = useState<CanvasFlow[]>(() => [
    ...doc.getMap<CanvasFlow>(FLOWS_MAP).values(),
  ]);

  useEffect(() => {
    const map = doc.getMap<CanvasFlow>(FLOWS_MAP);
    const sync = () => setFlows([...map.values()]);
    sync();
    map.observe(sync);
    return () => map.unobserve(sync);
  }, [doc]);

  const upsertFlow = (flow: CanvasFlow) => {
    doc.transact(() => {
      doc.getMap<CanvasFlow>(FLOWS_MAP).set(flow.id, flow);
    }, FLOW_ORIGIN);
  };

  const deleteFlow = (id: string) => {
    doc.transact(() => {
      doc.getMap<CanvasFlow>(FLOWS_MAP).delete(id);
    }, FLOW_ORIGIN);
  };

  return { flows, upsertFlow, deleteFlow };
}

export function focusCanvasStep(api: ExcalidrawImperativeAPI | null, elementId: string): boolean {
  if (!api) return false;
  const el = api.getSceneElements().find((item) => item.id === elementId && !item.isDeleted);
  if (!el) return false;
  api.scrollToContent([el], { fitToContent: true, animate: true });
  return true;
}

function FlowStepsList({
  flow,
  playing,
  activeStepIndex,
  editable,
  onPlay,
  onReorder,
  onRemove,
}: {
  flow: CanvasFlow;
  playing: boolean;
  activeStepIndex: number;
  editable: boolean;
  onPlay(stepIndex: number): void;
  onReorder(steps: CanvasFlowStep[]): void;
  onRemove(stepId: string): void;
}) {
  const scope = useId();
  const ids = flow.steps.map((step) => step.id);
  const move = (id: string, target: string, after: boolean) => {
    const nextIds = reorderIds(ids, [id], target, after);
    const byId = new Map(flow.steps.map((step) => [step.id, step]));
    onReorder(nextIds.map((stepId) => byId.get(stepId)!).filter(Boolean));
  };
  const reorder = usePointerReorder<HTMLDivElement>({
    scope,
    axis: "y",
    getDrag: (id) => {
      const step = flow.steps.find((entry) => entry.id === id);
      return step ? { id, label: step.label } : null;
    },
    onDrop: (drag, target, after) => {
      if (editable) move(drag.id, target, after);
    },
    onKeyboardMove: (id, direction) => {
      if (!editable) return;
      const target = ids[ids.indexOf(id) + direction];
      if (target) move(id, target, direction === 1);
    },
  });
  return (
    <div {...(editable ? reorder : {})} className="flex flex-col gap-1">
      {flow.steps.map((step, index) => {
        const isCurrent = playing && activeStepIndex === index;
        return (
          <Surface
            key={step.id}
            tone={isCurrent ? "none" : "card"}
            radius="sm"
            data-reorder-item={editable ? step.id : undefined}
            data-reorder-handle={editable ? "" : undefined}
            data-reorder-preview={editable ? "" : undefined}
            className={cn(
              "flex items-center gap-1.5 px-2 py-1",
              editable && "cursor-grab active:cursor-grabbing",
              isCurrent && "bg-tone-blue/15 text-tone-blue",
            )}
          >
            {editable ? (
              <Text bare tone="muted" className="flex shrink-0 opacity-60">
                <GripVertical aria-hidden className="size-(--ui-icon-detail)" />
              </Text>
            ) : null}
            <Pressable className="min-w-0 flex-1" onClick={() => onPlay(index)}>
              <Text
                as="span"
                size="caption"
                weight="medium"
                tone={isCurrent ? undefined : "default"}
                wrap
              >
                {index + 1}. {step.label}
              </Text>
              {step.note ? (
                <Text size="micro" tone="muted" full>
                  {step.note}
                </Text>
              ) : null}
            </Pressable>
            {editable ? (
              <RowTools>
                <IconButton label="Remove step" onClick={() => onRemove(step.id)}>
                  <Trash2 />
                </IconButton>
              </RowTools>
            ) : null}
          </Surface>
        );
      })}
    </div>
  );
}

export function WhiteboardFlowsDrawer({
  doc,
  api,
  editable,
  activeFlowId,
  activeStepIndex,
  onPlay,
  onStop,
}: {
  doc: Y.Doc;
  api: ExcalidrawImperativeAPI | null;
  editable: boolean;
  activeFlowId: string | null;
  activeStepIndex: number;
  onPlay(flowId: string, stepIndex?: number): void;
  onStop(): void;
}) {
  const { flows, upsertFlow, deleteFlow } = useCanvasFlows(doc);
  const [newName, setNewName] = useState("");
  const [stepNote, setStepNote] = useState("");

  const createFlow = () => {
    const name = newName.trim() || `Flow ${flows.length + 1}`;
    const flow: CanvasFlow = {
      id: `flow_${crypto.randomUUID().slice(0, 8)}`,
      name,
      steps: [],
    };
    upsertFlow(flow);
    setNewName("");
  };

  const addSelectedStep = (flow: CanvasFlow) => {
    if (!api) return;
    const selectedIds = Object.keys(api.getAppState().selectedElementIds ?? {}).filter(
      (id) => api.getAppState().selectedElementIds?.[id],
    );
    const elements = api.getSceneElements().filter((el) => !el.isDeleted);
    const target = selectedIds.length
      ? elements.find((el) => el.id === selectedIds[0])
      : (elements.find((el) => el.type === "frame") ?? elements[elements.length - 1]);
    if (!target) {
      notify({ message: "Select a frame or element on the canvas first.", tone: "error" });
      return;
    }
    const rawLabel =
      ("name" in target && typeof target.name === "string" && target.name.trim()) ||
      ("text" in target && typeof target.text === "string" && target.text.trim()) ||
      `${target.type} ${flow.steps.length + 1}`;
    const step: CanvasFlowStep = {
      id: `step_${crypto.randomUUID().slice(0, 8)}`,
      elementId: target.id,
      label: rawLabel.slice(0, 80),
      note: stepNote.trim() || undefined,
    };
    upsertFlow({ ...flow, steps: [...flow.steps, step] });
    setStepNote("");
  };

  const removeStep = (flow: CanvasFlow, stepId: string) => {
    upsertFlow({ ...flow, steps: flow.steps.filter((s) => s.id !== stepId) });
  };

  return (
    <div className="misty-scrollbar flex h-full flex-col gap-3 overflow-y-auto p-3">
      <Text size="meta" tone="muted" wrap>
        Connect frames or shapes into a play-through walkthrough. Select an element on the canvas
        and add it as the next step.
      </Text>
      {editable ? (
        <div className="flex items-center gap-1.5">
          <Input
            aria-label="New flow name"
            placeholder="Flow name (e.g. Onboarding)"
            className="flex-1"
            value={newName}
            onChange={(event) => setNewName(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") createFlow();
            }}
          />
          <Button variant="primary" size="sm" icon={Plus} onClick={createFlow}>
            New
          </Button>
        </div>
      ) : null}

      {flows.length === 0 ? (
        <EmptyState
          inline
          title="No flows yet"
          line="Create a flow to play through frames step by step."
        />
      ) : (
        <div className="flex flex-col gap-3">
          {flows.map((flow) => {
            const playing = activeFlowId === flow.id;
            return (
              <Surface
                key={flow.id}
                tone="card"
                edge="hairline"
                radius="md"
                className="flex flex-col gap-2 p-2.5"
              >
                <div className="flex items-center justify-between gap-2">
                  <Text size="meta" weight="semibold" className="flex-1">
                    {flow.name}
                  </Text>
                  <div className="flex items-center gap-1">
                    {playing ? (
                      <Button size="sm" variant="secondary" icon={Square} onClick={onStop}>
                        Stop
                      </Button>
                    ) : (
                      <Button
                        size="sm"
                        variant="secondary"
                        icon={Play}
                        disabled={flow.steps.length === 0}
                        onClick={() => onPlay(flow.id, 0)}
                      >
                        Play
                      </Button>
                    )}
                    {editable ? (
                      <IconButton
                        size="sm"
                        label={`Delete flow ${flow.name}`}
                        onClick={() => {
                          if (playing) onStop();
                          deleteFlow(flow.id);
                        }}
                      >
                        <Trash2 />
                      </IconButton>
                    ) : null}
                  </div>
                </div>

                {flow.steps.length > 0 ? (
                  <FlowStepsList
                    flow={flow}
                    playing={playing}
                    activeStepIndex={activeStepIndex}
                    editable={editable}
                    onPlay={(index) => onPlay(flow.id, index)}
                    onReorder={(steps) => upsertFlow({ ...flow, steps })}
                    onRemove={(stepId) => removeStep(flow, stepId)}
                  />
                ) : (
                  <Text size="caption" tone="muted">
                    No steps yet. Select a frame or shape and add it below.
                  </Text>
                )}

                {editable ? (
                  <div className="flex items-center gap-1 pt-1">
                    <Input
                      aria-label="Optional step note"
                      placeholder="Optional caption for selected element"
                      className="flex-1"
                      value={stepNote}
                      onChange={(event) => setStepNote(event.target.value)}
                    />
                    <Button
                      size="sm"
                      variant="quiet"
                      icon={Plus}
                      onClick={() => addSelectedStep(flow)}
                    >
                      Add selected
                    </Button>
                  </div>
                ) : null}
              </Surface>
            );
          })}
        </div>
      )}
    </div>
  );
}

export function WhiteboardFlowPlayerBar({
  flow,
  stepIndex,
  onStep,
  onStop,
}: {
  flow: CanvasFlow;
  stepIndex: number;
  onStep(nextIndex: number): void;
  onStop(): void;
}) {
  const step = flow.steps[stepIndex];
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      const inEditable = Boolean(
        target &&
        (target.tagName === "INPUT" ||
          target.tagName === "TEXTAREA" ||
          target.isContentEditable ||
          target.closest('input, textarea, [contenteditable="true"]')),
      );
      if (
        inEditable &&
        (event.key === "ArrowRight" || event.key === "ArrowLeft" || event.key === " ")
      ) {
        return;
      }
      if (event.key === "ArrowRight" || event.key === " ") {
        if (stepIndex < flow.steps.length - 1) {
          event.preventDefault();
          onStep(stepIndex + 1);
        }
      } else if (event.key === "ArrowLeft") {
        if (stepIndex > 0) {
          event.preventDefault();
          onStep(stepIndex - 1);
        }
      } else if (event.key === "Escape") {
        event.preventDefault();
        onStop();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [flow.steps.length, onStep, onStop, stepIndex]);

  if (!step) return null;
  return (
    <div className="pointer-events-none absolute right-0 bottom-4 left-0 z-30 flex justify-center px-4">
      <Surface
        tone="card"
        edge="hairline"
        radius="lg"
        className="pointer-events-auto flex max-w-xl items-center gap-2 px-3 py-2 shadow-md"
      >
        <IconButton
          label="Previous step"
          disabled={stepIndex <= 0}
          onClick={() => onStep(stepIndex - 1)}
        >
          <ChevronLeft />
        </IconButton>
        <div className="min-w-0 flex-1 px-1">
          <Text size="meta" weight="semibold">
            {flow.name}, {stepIndex + 1}/{flow.steps.length}: {step.label}
          </Text>
          {step.note ? (
            <Text size="caption" tone="muted">
              {step.note}
            </Text>
          ) : null}
        </div>
        <IconButton
          label="Next step"
          disabled={stepIndex >= flow.steps.length - 1}
          onClick={() => onStep(stepIndex + 1)}
        >
          <ChevronRight />
        </IconButton>
        <Button size="sm" variant="quiet" icon={Square} onClick={onStop}>
          Exit
        </Button>
      </Surface>
    </div>
  );
}
