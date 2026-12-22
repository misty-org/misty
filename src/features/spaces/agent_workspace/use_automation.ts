import { useCallback, useEffect, useRef, useState } from "react";
import { activeHostOf, computerDevicesOf, useHostsStore } from "@/features/account";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { errorText } from "@/shared/lib/format";
import type { AutomationWorkspace } from "./automation_owners";
import {
  hubAutomation as api,
  ownedBy,
  type AutomationMode,
  type AutomationSchedule,
  type WorkflowRun,
} from "./hub_automation";

export type AutomationProps = {
  spaceId: string;
  channels: readonly SpaceConversation[];
  mode: AutomationMode;
  /** Shows and creates only this workspace's automations. Left out, all of them are listed. */
  workspace?: AutomationWorkspace;
  createSignal?: number;
  searchQuery?: string;
  onEditingChange?: (locked: boolean) => void;
  openThread: (channelId: string, threadId: string) => void;
};

export function writableChannel(channel: SpaceConversation) {
  return (
    channel.kind === "agent" &&
    !channel.archived_at &&
    !channel.agent_unavailable &&
    channel.readable !== false &&
    channel.project_member !== false &&
    Boolean(channel.agent_id) &&
    channel.permissions?.includes("messages.write") === true
  );
}

export function useAutomationTargets(spaceId: string, channels: readonly SpaceConversation[]) {
  const devices = useHostsStore((state) => state.devices);
  const preferred = useHostsStore((state) => state.activeHostId);
  const loaded = useHostsStore((state) => state.loaded);
  const error = useHostsStore((state) => state.error);
  const hosts = computerDevicesOf(devices).filter((device) => device.remote_control);
  const main = activeHostOf(devices, preferred);
  const available = channels.filter((c) => c.space_id === spaceId && writableChannel(c));
  const [channel, setChannel] = useState("");
  const [computer, setComputer] = useState<string>();
  const host = computer ?? (main?.remote_control ? main.id : "");
  const destination = (id: string, target?: string) =>
    [
      channels.find((c) => c.id === id && c.readable !== false)?.title ?? "Unavailable channel",
      target
        ? hosts.find((d) => d.id === target)?.name || "Unavailable computer"
        : "Unassigned computer",
    ].join(", ");
  const canQueue = (id: string, target?: string) =>
    Boolean(
      loaded && !error && available.some((c) => c.id === id) && hosts.some((d) => d.id === target),
    );
  return {
    channel,
    setChannel,
    host,
    setComputer,
    hosts,
    available,
    loaded,
    error,
    canQueue,
    destination,
  };
}

export function useAutomationHistory(spaceId: string, accountId: string, mode: AutomationMode) {
  const [tasks, setTasks] = useState<AutomationSchedule[]>([]);
  const [runs, setRuns] = useState<WorkflowRun[]>([]);
  const [moreRuns, setMoreRuns] = useState(false);
  const depth = useRef(1);
  const paging = useRef(false);
  const [busy, setBusy] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const [available, setAvailable] = useState(false);
  const [error, setError] = useState("");
  const [readError, setReadError] = useState("");
  const pending = useRef(false);
  const alive = useRef(true);
  const reading = useRef<AbortController | undefined>(undefined);
  const own = useCallback(
    (item: AutomationSchedule | WorkflowRun) => ownedBy(item, spaceId, accountId),
    [spaceId, accountId],
  );
  const read = useCallback(
    async (older = false) => {
      if (pending.current || paging.current) return;
      if (older) {
        paging.current = true;
        setBusy(true);
      }
      reading.current?.abort();
      const controller = new AbortController();
      reading.current = controller;
      const { signal } = controller;
      try {
        if (mode === "workflows") {
          const result = await api.workflows(spaceId, signal, depth.current + (older ? 1 : 0));
          if (!signal.aborted) {
            setRuns(result.rows.filter(own));
            setMoreRuns(result.more);
            depth.current = result.pages;
          }
        } else {
          const rows = await api.schedules(spaceId, signal);
          if (!signal.aborted) setTasks(rows.filter(own));
        }
        if (!signal.aborted) {
          setAvailable(true);
          setReadError("");
        }
      } catch (reason) {
        if (!signal.aborted) {
          setTasks([]);
          setRuns([]);
          setMoreRuns(false);
          depth.current = 1;
          setAvailable(false);
          setReadError(errorText(reason));
        }
      } finally {
        if (older) {
          paging.current = false;
          if (!signal.aborted) setBusy(false);
        }
        if (!signal.aborted) setLoaded(true);
      }
    },
    [spaceId, mode, own],
  );
  const refresh = () => {
    if (pending.current || paging.current) return;
    setError("");
    setLoaded(false);
    void useHostsStore
      .getState()
      .load()
      .catch(() => undefined);
    void read();
  };
  useEffect(() => {
    alive.current = true;
    void useHostsStore
      .getState()
      .load()
      .catch(() => undefined);
    void read();
    const recover = () => {
      if (document.visibilityState === "visible") {
        void useHostsStore
          .getState()
          .load()
          .catch(() => undefined);
        void read();
      }
    };
    const interval = window.setInterval(recover, 30000);
    document.addEventListener("visibilitychange", recover);
    window.addEventListener("focus", recover);
    return () => {
      alive.current = false;
      reading.current?.abort();
      window.clearInterval(interval);
      document.removeEventListener("visibilitychange", recover);
      window.removeEventListener("focus", recover);
    };
  }, [read]);

  const act = async (operation: () => Promise<void>, reload = false) => {
    if (!alive.current || pending.current || paging.current || !available || !loaded) return;
    pending.current = true;
    reading.current?.abort();
    setBusy(true);
    setError("");
    let failed = false;
    try {
      await operation();
    } catch (reason) {
      if (alive.current) {
        const changed =
          reason &&
          typeof reason === "object" &&
          "code" in reason &&
          reason.code === "schedule_changed";
        setError(
          changed
            ? "This schedule changed. Review the latest version before trying again."
            : errorText(reason),
        );
      }
      failed = true;
    } finally {
      pending.current = false;
      if (alive.current) {
        setBusy(false);
        if (failed || reload) void read();
      }
    }
  };
  const save = (item: AutomationSchedule) => {
    if (!own(item)) throw new Error("Schedule no longer available.");
    if (alive.current) setTasks((before) => [item, ...before.filter((old) => old.id !== item.id)]);
  };
  const update = (item: WorkflowRun) => {
    if (!own(item)) throw new Error("Workflow no longer available.");
    if (alive.current) setRuns((before) => [item, ...before.filter((old) => old.id !== item.id)]);
  };
  return {
    tasks,
    runs,
    olderRuns: moreRuns ? () => void read(true) : undefined,
    save,
    update,
    act,
    refresh,
    busy,
    error: readError || error,
    loaded,
    available,
    alive,
    setTasks,
  };
}
