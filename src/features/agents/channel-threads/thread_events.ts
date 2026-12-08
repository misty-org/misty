export interface SpaceEventLike {
  type: string;
  space_id?: string;
  payload?: Record<string, unknown>;
}

export const agentThreadEvent = "misty:agent-thread-event";

type ThreadRuntime = { handleThreadEvent(event: SpaceEventLike): void };

let runtime: Promise<ThreadRuntime> | null = null;

export const loadThreadRuntime = (): Promise<ThreadRuntime> =>
  (runtime ??= import("./thread_runtime"));

export function listenForThreadEvents(): () => void {
  const listener = (event: Event) => {
    const detail = (event as CustomEvent<SpaceEventLike>).detail;
    if (!detail?.type) return;
    void loadThreadRuntime().then((module) => module.handleThreadEvent(detail));
  };
  window.addEventListener(agentThreadEvent, listener);
  return () => window.removeEventListener(agentThreadEvent, listener);
}
