// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.

import { useCallback, useEffect, useRef, useState } from "react";
import { useCachedResource } from "@/api/cache/cached_resource";
import { DesktopSettingsNotice, DesktopSettingsRow } from "@/features/settings";
import { Button, ErrorState, Input, PaneLoading, Switch, Text } from "@misty/ui";
import { proxyAPI, type ProxySettings } from "./api";
import { notifyProxyChanged, useProxyStatus } from "./use_proxy_status";
import { errorText } from "@/shared/lib/format";

const DEFAULT_PROXY_URL = "http://127.0.0.1:7890";

const PROXY_KEY = "engine-config/proxy";

export function NetworkSection() {
  const proxy = useCachedResource<ProxySettings>(PROXY_KEY, proxyAPI.get, { persist: false });
  const settings = proxy.data ?? null;
  const setProxy = proxy.set;
  const [enabledDraft, setEnabledDraft] = useState(() => settings?.enabled ?? false);
  const [urlDraft, setUrlDraft] = useState(() => settings?.url ?? "");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const synced = useRef(settings);
  const drafts = useRef({ enabled: enabledDraft, url: urlDraft });
  useEffect(() => {
    drafts.current = { enabled: enabledDraft, url: urlDraft };
  }, [enabledDraft, urlDraft]);
  useEffect(() => {
    if (!settings || settings === synced.current) return;
    const before = synced.current;
    const edited = before
      ? drafts.current.enabled !== before.enabled || drafts.current.url !== (before.url ?? "")
      : drafts.current.enabled !== false || drafts.current.url !== "";
    synced.current = settings;
    if (edited) return;
    setEnabledDraft(settings.enabled);
    setUrlDraft(settings.url ?? "");
  }, [settings]);
  const loadError = proxy.error && !settings && !proxy.loading ? errorText(proxy.error) : null;

  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(null), 2600);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const persisted: ProxySettings = settings ?? { enabled: false, url: null };
  const persistedUrl = persisted.url ?? "";
  const proxyStatus = useProxyStatus(Boolean(persisted.enabled));

  const persist = useCallback(
    async (
      enabled: boolean,
      url: string | null,
      done: string,
      rollback: ProxySettings,
      revertOnFail: boolean,
    ) => {
      setSaving(true);
      setError(null);
      setNotice(null);
      try {
        const saved = await proxyAPI.set(enabled, url);
        synced.current = saved;
        setProxy(saved);
        setNotice(done);
        notifyProxyChanged();
        return true;
      } catch (e) {
        if (revertOnFail) {
          setEnabledDraft(rollback.enabled);
          setUrlDraft(rollback.url ?? "");
        }
        setError(errorText(e));
        return false;
      } finally {
        setSaving(false);
      }
    },
    [setProxy],
  );

  const onToggle = (checked: boolean) => {
    if (saving || !settings) return;
    setError(null);
    setNotice(null);
    if (checked) {
      setEnabledDraft(true);
      return;
    }
    setEnabledDraft(false);
    if (!persisted.enabled) return;
    void persist(
      false,
      persisted.url,
      "The proxy is off; new requests go direct.",
      persisted,
      true,
    );
  };

  const onSave = () => {
    if (saving || !settings) return;
    const trimmed = urlDraft.trim();
    if (enabledDraft && !trimmed) {
      setError("Enter a proxy address to turn the proxy on.");
      return;
    }
    void persist(
      enabledDraft,
      trimmed || null,
      persisted.enabled ? "Proxy saved." : "The proxy is on for new requests.",
      persisted,
      false,
    );
  };

  const dirty = persisted.enabled !== enabledDraft || persistedUrl !== urlDraft;
  const unreachableNote =
    persisted.enabled &&
    !error &&
    !notice &&
    proxyStatus?.enabled &&
    !proxyStatus.reachable &&
    proxyStatus.error
      ? proxyStatus.error
      : null;

  return (
    <>
      {error ? <DesktopSettingsNotice>{error}</DesktopSettingsNotice> : null}
      {notice ? <DesktopSettingsNotice>{notice}</DesktopSettingsNotice> : null}
      {loadError ? (
        <ErrorState
          inline
          title="Couldn't read the proxy"
          line={loadError}
          action={{ label: "Try again", onClick: () => void proxy.reload() }}
        />
      ) : (
        <>
          <DesktopSettingsRow
            label="Use a proxy"
            description="For the engines Misty starts and its downloads of skills, versions and prices."
          >
            {settings ? (
              <Switch
                aria-label="Use a proxy"
                checked={enabledDraft}
                disabled={saving}
                onCheckedChange={onToggle}
              />
            ) : (
              <PaneLoading label="Use a proxy" row />
            )}
          </DesktopSettingsRow>
          {enabledDraft ? (
            <DesktopSettingsRow
              label="Proxy address"
              description="http, https or socks5. SOCKS reaches the engines only."
            >
              <div className="flex flex-col items-end gap-1.5">
                <div className="flex items-center gap-2">
                  <Input
                    aria-label="Proxy address"
                    className="w-64"
                    value={urlDraft}
                    placeholder={DEFAULT_PROXY_URL}
                    disabled={!settings}
                    onChange={(event) => {
                      setUrlDraft(event.target.value);
                      setError(null);
                    }}
                  />
                  <Button
                    variant="primary"
                    disabled={!settings || saving || !dirty}
                    onClick={onSave}
                  >
                    {saving && enabledDraft ? "Checking…" : "Save"}
                  </Button>
                </div>
                {unreachableNote ? (
                  <Text as="p" bare size="meta" tone="danger" wrap className="max-w-80 text-right">
                    {unreachableNote}
                  </Text>
                ) : null}
              </div>
            </DesktopSettingsRow>
          ) : null}
        </>
      )}
    </>
  );
}
