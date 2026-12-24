// Code help in the open files. The language server runs on the computer with the project, once the person allowed it
// for that project. The phone carries messages between it and the editor's page.
import {
  clearLanguageDiagnostics,
  lspStatusKey,
  publishLspDiagnostics,
  setLspServerStatus,
  useEditorDiagnosticsStore,
} from "@misty/work/project/editor_diagnostics_store";
import { CONNECTION_LOST } from "@misty/work/project/device_projects";
import { detectLspLanguage, type LspLanguage } from "@misty/work/project/editor_lsp_types";
import { diskPathOf, parseRemoteFolder, pathOf } from "@misty/work/project/remote_folder";
import { useCallback, useEffect, useMemo, useState } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { reasonOf } from "@/model/reason";
import { keptOnPhone } from "@/model/kept";
import { useProjectOnline } from "./documents";
import { deviceProjects } from "./projects";

type Trust = { trusted: Record<string, boolean> };

/** The projects whose language servers may run their code. The computer asks for it too, and keeps its own answer. */
const useTrust = create<Trust>()(persist((): Trust => ({ trusted: {} }), { name: "code_help_trust", storage: keptOnPhone<Trust>() }));

/** Whether each project's servers may run, by its address, for the settings page. */
export const useTrustedProjects = () => useTrust((state) => state.trusted);
export function trustProject(project: string, on: boolean) {
  useTrust.setState(({ trusted }) => {
    const { [project]: _, ...others } = trusted;
    return { trusted: on ? { ...others, [project]: true } : others };
  });
}

/** The pages that hear a server, by project and language. */
const pages = new Map<string, Set<(payload: string) => void>>();
const starting = new Map<string, Promise<void>>();
const again = 5_000;
const idle = 15_000;

deviceProjects.onDeviceLspEvent((project, event) => {
  const key = lspStatusKey(project, event.language);
  if (event.kind === "message") {
    try {
      const { method, params } = JSON.parse(event.payload) as { method?: string; params?: { uri?: string; diagnostics?: unknown } };
      if (method === "textDocument/publishDiagnostics" && params?.uri && Array.isArray(params.diagnostics))
        publishLspDiagnostics(project, diskPathOf(project), params.uri, params.diagnostics);
    } catch {
      // Only the page can say that it isn't a message.
    }
    pages.get(key)?.forEach((hear) => hear(event.payload));
    return;
  }
  const { language, state, detail } = event;
  const before = useEditorDiagnosticsStore.getState().statuses.get(key);
  setLspServerStatus(project, {
    language,
    state,
    detail,
    binary: before?.binary ?? null,
    installHint: before?.installHint ?? null,
    canInstall: before?.canInstall ?? false,
  });
  if (state === "crashed" || state === "restarting") clearLanguageDiagnostics(project, language);
});

const deviceOf = (project: string) => parseRemoteFolder(project)?.name ?? "";

function start(project: string, language: LspLanguage) {
  const key = lspStatusKey(project, language);
  let running = starting.get(key);
  if (!running) {
    running = deviceProjects
      .sendDeviceLspStart(deviceOf(project), pathOf(project), language, true)
      .then((status) => setLspServerStatus(project, status))
      .finally(() => starting.delete(key));
    starting.set(key, running);
  }
  return running;
}

/** What helps with one open file, and what the person has to say or install first. */
export function useCodeHelp(project: string | undefined, relative: string, on: boolean) {
  const language = useMemo(() => (on && project ? detectLspLanguage(relative) : null), [on, project, relative]);
  const key = language && project ? lspStatusKey(project, language) : "";
  const status = useEditorDiagnosticsStore((state) => (key ? state.statuses.get(key) : undefined));
  const trusted = useTrust((state) => (project ? Boolean(state.trusted[project]) : false));
  const online = useProjectOnline(project);
  const [problem, setProblem] = useState<string>();
  const [installing, setInstalling] = useState(false);

  // Asking whether it is installed starts nothing.
  useEffect(() => {
    if (!project || !language || !online) return;
    deviceProjects
      .sendDeviceLspStatus(deviceOf(project), pathOf(project), language)
      .then((found) => setLspServerStatus(project, found))
      .catch(() => undefined);
  }, [language, online, project]);

  const lost = status?.state === "stopped" && status.detail === CONNECTION_LOST;
  const waiting = !status || status.state === "stopped";
  useEffect(() => {
    if (!project || !language || !trusted || !online || !waiting) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let wanted = true;
    const begin = () =>
      start(project, language).then(
        () => wanted && setProblem(undefined),
        (error: unknown) => {
          if (!wanted) return;
          setProblem(reasonOf(error));
          timer = setTimeout(() => void begin(), again);
        },
      );
    void begin();
    return () => {
      wanted = false;
      clearTimeout(timer);
    };
  }, [language, lost, online, project, trusted, waiting]);

  const install = useCallback(async () => {
    if (!project || !language) return;
    setInstalling(true);
    setProblem(undefined);
    try {
      const done = await deviceProjects.sendDeviceLspInstall(deviceOf(project), pathOf(project), language, true);
      if (!done.installed) throw new Error(done.message);
      await start(project, language);
    } catch (error) {
      setProblem(reasonOf(error));
    } finally {
      setInstalling(false);
    }
  }, [language, project]);

  const restart = useCallback(async () => {
    if (!project || !language) return;
    setProblem(undefined);
    try {
      await deviceProjects.sendDeviceLspStop(deviceOf(project), pathOf(project), language).catch(() => undefined);
      await start(project, language);
    } catch (error) {
      setProblem(reasonOf(error));
    }
  }, [language, project]);

  return { language, status, trusted, problem, installing, install, restart, running: status?.state === "running" && trusted };
}

/** Hears what a server says until the answer is called. */
export function hearServer(project: string, language: LspLanguage, hear: (payload: string) => void) {
  const key = lspStatusKey(project, language);
  const all = pages.get(key) ?? new Set();
  pages.set(key, all.add(hear));
  return () => {
    all.delete(hear);
    if (all.size) return;
    // A phone keeps no server running that no open file uses. Going from one file to the next takes a moment.
    setTimeout(() => {
      if (all.size || pages.get(key) !== all) return;
      pages.delete(key);
      void deviceProjects.sendDeviceLspStop(deviceOf(project), pathOf(project), language).catch(() => undefined);
      useEditorDiagnosticsStore.setState(({ statuses }) => ({ statuses: new Map([...statuses].filter(([other]) => other !== key)) }));
    }, idle);
  };
}

export const sayToServer = (project: string, language: LspLanguage, messages: string[]) =>
  deviceProjects.sendDeviceLspMessages(deviceOf(project), pathOf(project), language, messages);
