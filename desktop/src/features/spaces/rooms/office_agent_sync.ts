export const OFFICE_AGENT_DOMAINS = ["docs", "sheets", "slides", "canvas", "whiteboard"] as const;

export type OfficeAgentDomain = (typeof OFFICE_AGENT_DOMAINS)[number];

export const OFFICE_ARTIFACT_UPDATED_EVENT = "misty:office-artifact-updated";

export interface OfficeEditEvent {
  spaceId: string;
  domain: OfficeAgentDomain;
  artifactId?: string;
  action: string;
  runId: string;
  timestamp: number;
}

const READ_ONLY_ACTIONS: Readonly<Record<OfficeAgentDomain, ReadonlySet<string>>> = {
  docs: new Set(["list", "read", "find", "export", "render", "render_page"]),
  sheets: new Set(["list", "read", "find", "export", "column_stats"]),
  slides: new Set(["list", "read", "find_text", "export", "render", "render_slide"]),
  canvas: new Set(["list", "read", "board_read"]),
  whiteboard: new Set(["list", "read"]),
};

export function isOfficeAgentDomain(name: string): name is OfficeAgentDomain {
  return (OFFICE_AGENT_DOMAINS as readonly string[]).includes(name);
}

export function isOfficeMutatingAction(domain: OfficeAgentDomain, action: string): boolean {
  const clean = action.trim();
  if (!clean) return false;
  return !READ_ONLY_ACTIONS[domain].has(clean);
}

export function publishOfficeEditEvent(event: OfficeEditEvent): void {
  if (typeof window === "undefined") return;
  window.dispatchEvent(
    new CustomEvent<OfficeEditEvent>(OFFICE_ARTIFACT_UPDATED_EVENT, { detail: event }),
  );
}

export function subscribeOfficeEditEvents(
  filter: {
    spaceId: string;
    domain?: OfficeAgentDomain;
    artifactId?: string;
  },
  listener: (event: OfficeEditEvent) => void,
): () => void {
  if (typeof window === "undefined") return () => undefined;
  const handler = (raw: Event) => {
    const detail = (raw as CustomEvent<OfficeEditEvent>).detail;
    if (!detail || detail.spaceId !== filter.spaceId) return;
    if (filter.domain && detail.domain !== filter.domain) return;
    if (filter.artifactId && detail.artifactId && detail.artifactId !== filter.artifactId) return;
    listener(detail);
  };
  window.addEventListener(OFFICE_ARTIFACT_UPDATED_EVENT, handler);
  return () => window.removeEventListener(OFFICE_ARTIFACT_UPDATED_EVENT, handler);
}
