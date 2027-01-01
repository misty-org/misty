import { useNotice } from "@misty-ui/desktop";
import { useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useLocation, useNavigate } from "react-router-dom";
import { routes } from "@app/shell/routes";
import { invoke } from "@api/native/invoke";
import { settingsBoolean, useSettingsStore } from "@features/settings";
import { hasTauriInternals } from "@shared/platform/tauri";
import { ReleaseNotesDialog } from "./ReleaseNotesDialog";
import { useAppUpdateRequired } from "@api/client/appVersion";
import { requestUpdateCheck } from "./updateCheckRequest";
import { checkSelfUpdate, followSelfUpdate, useSelfUpdate } from "./selfUpdate";

const minCheckIntervalMs = 6 * 60 * 60_000;

export function SignedOutUpdateCheck() {
  const navigate = useNavigate();
  const location = useLocation();
  const available = useSelfUpdate((state) => state.phase === "available");
  const enabled = useSettingsStore((s) =>
    settingsBoolean(s.settings?.document ?? {}, "general", "auto_update_enabled", true),
  );
  useEffect(() => {
    followSelfUpdate();
    if (enabled && hasTauriInternals()) void checkSelfUpdate().catch(() => undefined);
  }, [enabled]);
  useEffect(() => {
    if (available && location.pathname !== routes.update)
      navigate(routes.update, { replace: true, state: { from: location.pathname } });
  }, [available, location.pathname, navigate]);
  return null;
}

export function UpdateNotices({ accountScope }: { accountScope: string }) {
  const [notice, setNotice] = useState("");
  const [dismissed, setDismissed] = useState("");
  const navigate = useNavigate();
  const location = useLocation();
  const required = useAppUpdateRequired((state) => state.minimum);
  const update = useSelfUpdate();
  const enabled = useSettingsStore((s) =>
    settingsBoolean(s.settings?.document ?? {}, "general", "auto_update_enabled", true),
  );
  const found = update.phase === "available" ? (update.version ?? "") : "";
  const key = JSON.stringify([accountScope, notice]);
  useEffect(() => followSelfUpdate(), []);
  useEffect(() => {
    if (!hasTauriInternals()) return;
    void invoke("tray_update", { version: found }).catch(() => undefined);
  }, [found]);
  const here = `${location.pathname}${location.search}${location.hash}`;
  const openUpdate = useRef<(replace?: boolean) => void>(() => {});
  openUpdate.current = (replace = false) =>
    navigate(routes.update, { replace, state: { from: here } });
  useEffect(() => {
    if (required !== null) openUpdate.current(true);
  }, [required]);
  useEffect(() => {
    if (!hasTauriInternals()) return;
    const remove = getCurrentWindow().listen("misty://tray-check-updates", () => {
      if (useSelfUpdate.getState().phase === "available") openUpdate.current();
      else requestUpdateCheck();
    });
    return () => void remove.then((stop) => stop());
  }, []);
  useEffect(() => {
    const show = (event: Event) => {
      setNotice(String((event as CustomEvent).detail));
      setDismissed("");
    };
    window.addEventListener("misty:workspace-notice", show);
    return () => window.removeEventListener("misty:workspace-notice", show);
  }, []);
  useEffect(() => {
    if (!accountScope || !enabled || !hasTauriInternals()) return;
    let last = 0;
    const run = () => {
      if (Date.now() - last < minCheckIntervalMs) return;
      last = Date.now();
      void checkSelfUpdate().catch(() => undefined);
    };
    let timer: ReturnType<typeof setTimeout> | undefined;
    const schedule = (delay: number) => {
      timer = setTimeout(() => {
        run();
        schedule(minCheckIntervalMs * (0.75 + Math.random() * 0.5));
      }, delay);
    };
    run();
    schedule(minCheckIntervalMs * (0.75 + Math.random() * 0.5));
    window.addEventListener("focus", run);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("focus", run);
    };
  }, [accountScope, enabled]);
  const showNotice = Boolean(notice) && key !== dismissed;
  const dismiss = () => {
    setDismissed(key);
    setNotice("");
  };
  useNotice(showNotice, { message: notice, onDismiss: dismiss });
  useNotice(update.phase === "available" && required === null, {
    message: `Misty ${update.version ?? ""} is available`,
    action: { label: "Update", onSelect: () => openUpdate.current() },
  });
  return <ReleaseNotesDialog />;
}
