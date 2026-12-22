const startupPreferenceKey = "misty:startup-preference:v1";

interface StartupPreference {
  reopenLastSession: boolean;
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
    };
  } catch {
    return { reopenLastSession: true };
  }
}

export function resolveStartupRoute(lastRoute: string): string {
  const preference = readStartupPreference();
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
