import { agentDraftsPath } from "@/shared/lib/agent_draft_route";

const startupPreferenceKey = "misty:startup-preference:v1";

interface StartupPreference {
  reopenLastSession: boolean;
  openPrivateDraft?: boolean;
}

export function configureStartupPreference(preference: StartupPreference): void {
  try {
    window.localStorage.setItem(startupPreferenceKey, JSON.stringify(preference));
  } catch {}
}

function readStartupPreference(): StartupPreference {
  try {
    const raw = window.localStorage.getItem(startupPreferenceKey);
    if (!raw) return { reopenLastSession: true };
    const parsed = JSON.parse(raw) as Partial<StartupPreference>;
    return {
      reopenLastSession: parsed.reopenLastSession !== false,
      openPrivateDraft: parsed.openPrivateDraft === true,
    };
  } catch {
    return { reopenLastSession: true };
  }
}

export function resolveStartupRoute(lastRoute: string, hasSpace = false): string {
  const preference = readStartupPreference();
  if (hasSpace && preference.openPrivateDraft) return agentDraftsPath;
  if (preference.reopenLastSession) {
    const path = lastRoute.split(/[?#]/)[0];
    return /^\/(?:spaces|work|browser|terminal|tasks|activity|automations|skills|plugins|hub|chats|library|mobile)(\/|$)/.test(
      path,
    )
      ? lastRoute
      : "/work";
  }
  return "/work";
}

export function startsWithLocalDraft(): boolean {
  return readStartupPreference().openPrivateDraft === true;
}
