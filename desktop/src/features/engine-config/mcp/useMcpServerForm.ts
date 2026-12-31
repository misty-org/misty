import { useEffect, useState } from "react";
import { notify } from "@misty-ui/desktop";
import { directAppsAPI } from "@/api/directApps";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { mcpAPI } from "./api";
import { errorMessageOf } from "./errorMessage";
import {
  buildSaveRequest,
  draftOfJson,
  draftOfSaved,
  newServerDraft,
  type McpServerDraft,
} from "./mcpServerDraft";
import type { McpDeleteRequest, McpInspectResult, McpSaveRequest } from "./types";

export interface McpServerFormOptions {
  /** Pass an existing `entryId` (`managed:<id>` or `claude_user:<name>`) to edit, or `null` to add. */
  editEntryId?: string | null;
  workspace?: string | null;
  onClose: () => void;
  onSave: (request: McpSaveRequest) => Promise<unknown>;
  onDelete?: (request: McpDeleteRequest) => Promise<void>;
}

export type McpServerForm = ReturnType<typeof useMcpServerForm>;

/** The add and edit form's draft of a server, and what its buttons do with it. */
export function useMcpServerForm({
  editEntryId = null,
  workspace = null,
  onClose,
  onSave,
  onDelete,
}: McpServerFormOptions) {
  const [loading, setLoading] = useState(Boolean(editEntryId));
  const [loadError, setLoadError] = useState("");
  const [inspected, setInspected] = useState<McpInspectResult | null>(null);
  const [draft, setDraft] = useState(newServerDraft);
  const [saving, setSaving] = useState(false);
  const [signingIn, setSigningIn] = useState(false);
  const [submitError, setSubmitError] = useState("");
  const [checkStatus, setCheckStatus] = useState<{ ok: boolean; message: string } | null>(null);
  const [checking, setChecking] = useState(false);

  const change = (patch: Partial<McpServerDraft>) => setDraft((prev) => ({ ...prev, ...patch }));
  const clearError = () => setSubmitError("");

  useEffect(() => {
    if (!editEntryId) {
      setLoading(false);
      return;
    }
    let active = true;
    setLoading(true);
    setLoadError("");
    void mcpAPI
      .inspect(editEntryId, workspace)
      .then((info) => {
        if (!active) return;
        setInspected(info);
        setDraft((prev) => ({ ...prev, ...draftOfSaved(info) }));
      })
      .catch((cause) => {
        if (active) {
          setLoadError(errorMessageOf(cause, "Couldn't read that MCP server's configuration."));
        }
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [editEntryId, workspace]);

  const isCliOrigin = inspected?.origin === "cli";
  const readonlyReason = inspected && !inspected.writable ? inspected.readonlyReason : null;
  const busy = saving || loading || signingIn;
  const locked = busy || Boolean(readonlyReason);
  const savedName = inspected?.name ?? draft.name.trim();

  const build = () => buildSaveRequest(draft, editEntryId, isCliOrigin ? inspected.engines : null);

  /** Fills the form from a pasted config, and says whether it could. */
  const applyJson = (text: string): boolean => {
    try {
      change(draftOfJson(text, draft.name));
      notify({ message: "Filled MCP configuration from pasted JSON." });
      return true;
    } catch (cause) {
      setSubmitError(
        cause instanceof Error ? `Invalid JSON config: ${cause.message}` : "Invalid JSON config.",
      );
      return false;
    }
  };

  const checkBeforeSaving = async () => {
    setChecking(true);
    setCheckStatus(null);
    try {
      const built = build();
      if ("error" in built) {
        setCheckStatus({ ok: false, message: built.error });
        return;
      }
      if (built.request.transport === "stdio") {
        setCheckStatus({
          ok: true,
          message: `Command "${built.request.command}" ready with ${built.request.args.length} argument(s).`,
        });
      } else {
        const parsed = new URL(built.request.url!);
        setCheckStatus({
          ok: true,
          message: `Address ${parsed.hostname} is ready (${built.request.transport.toUpperCase()}, auth: ${built.request.authMode}).`,
        });
      }
    } catch (cause) {
      setCheckStatus({
        ok: false,
        message: cause instanceof Error ? cause.message : "Configuration check failed.",
      });
    } finally {
      setChecking(false);
    }
  };

  const handleSubmit = async () => {
    setSubmitError("");
    const built = build();
    if ("error" in built) {
      setSubmitError(built.error);
      return;
    }
    setSaving(true);
    try {
      await onSave(built.request);
      notify({
        message: editEntryId
          ? `Saved MCP server ${built.request.name}.`
          : `Added MCP server ${built.request.name}.`,
      });
      onClose();
    } catch (cause) {
      setSubmitError(errorMessageOf(cause, "Couldn't save the MCP server."));
    } finally {
      setSaving(false);
    }
  };

  const handleOAuthSignIn = async () => {
    const cleanUrl = draft.url.trim();
    const cleanName = draft.name.trim() || "MCP server";
    if (!cleanUrl.startsWith("https://")) {
      setSubmitError("Enter an https:// server URL before starting OAuth sign-in.");
      return;
    }
    setSubmitError("");
    setSigningIn(true);
    try {
      const started = await directAppsAPI.connect(cleanUrl, cleanName);
      await openExternalLink(started.url);
      notify({ message: `Opened sign-in for ${cleanName} in your browser.` });
    } catch (cause) {
      setSubmitError(errorMessageOf(cause, "Couldn't start OAuth sign-in for this server."));
    } finally {
      setSigningIn(false);
    }
  };

  const handleDeleteConfirm = async () => {
    if (!editEntryId || !onDelete) return;
    await onDelete({
      entryId: editEntryId,
      engine: inspected?.engines[0],
      name: savedName,
    });
    notify({ message: `Removed MCP server ${savedName}.` });
    onClose();
  };

  /** For every text field: nothing fills or corrects what is typed, and it waits while saving. */
  const inputProps = {
    autoComplete: "off",
    autoCapitalize: "none",
    spellCheck: false,
    "data-1p-ignore": true,
    disabled: locked,
  };

  return {
    draft,
    change,
    clearError,
    inputProps,
    loading,
    loadError,
    submitError,
    saving,
    busy,
    locked,
    checking,
    checkStatus,
    isCliOrigin,
    readonlyReason,
    savedName,
    applyJson,
    checkBeforeSaving,
    handleSubmit,
    handleOAuthSignIn,
    handleDeleteConfirm,
  };
}
