import { useEffect, useMemo, useRef } from "react";
import type { ActionBarItem } from "@misty-ui/desktop";
import { useWorkspaceViewFocused } from "@app/windows";
import { updateBuildThread, type BuildThread } from "./buildThreads";
import { useBuildComposerExtras } from "./BuildComposerControls";
import { useWorkComposerControls } from "./workspaces/WorkComposerControls";
import type { localPlatformInfo } from "./workspaces/workspaceSessionSupport";
import type { TerminalAgentId } from "@features/agents";
import type { EngineOption } from "./engineModelCatalog";

/** What the bar of a thread's composer offers: its computer, its model and how the agent works. */
export function useThreadComposerControls({
  account,
  scope,
  thread,
  folder,
  engine,
  engineLabel,
  engineOptions,
  localDevice,
  disabled,
  offline,
}: {
  account: string;
  scope: string;
  thread: BuildThread;
  folder?: string;
  engine?: TerminalAgentId;
  engineLabel: string;
  engineOptions: readonly EngineOption[];
  localDevice: ReturnType<typeof localPlatformInfo>;
  disabled: boolean;
  /** Its computer can’t be reached, so the thread is only read. */
  offline: boolean;
}) {
  const {
    items: runtimeItems,
    device,
    deviceReadiness,
  } = useWorkComposerControls({
    account,
    scope,
    conversationId: thread.id,
    engine,
    localDevice,
    folder,
    workspaceId: thread.id,
    disabled,
    includeModel: false,
    showModeLabel: true,
  });

  const { items: buildExtras, openModelPicker } = useBuildComposerExtras({
    account,
    thread,
    checkout: folder,
    engineOptions,
    activeEngine: engine,
    activeEngineLabel: engineLabel,
    disabled,
    onSelectEngine: (next) => updateBuildThread(scope, thread.id, { engine: next }, false),
  });

  // A thread that still has no usable agent asks for one once its engines load.
  const askedForModel = useRef(false);
  const noModel = !offline && !engine && !thread.started && engineOptions.length > 0;
  const lacksModel = useWorkspaceViewFocused(noModel) && noModel;
  useEffect(() => {
    if (!lacksModel || askedForModel.current) return;
    const frame = requestAnimationFrame(() => {
      askedForModel.current = true;
      openModelPicker();
    });
    return () => cancelAnimationFrame(frame);
  }, [lacksModel, openModelPicker]);

  const composerItems = useMemo<ActionBarItem[]>(
    () => [...runtimeItems, ...buildExtras],
    [buildExtras, runtimeItems],
  );

  return { composerItems, device, deviceReadiness, openModelPicker };
}
