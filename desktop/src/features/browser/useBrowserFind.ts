// A search belongs to a single live guest. Never retain the query in settings,
// history, shortcuts, the agent log or the browser recovery record.
import { invoke } from "@api/native/invoke";
import { useCallback, useLayoutEffect, useState } from "react";
import type { BrowserFindProps } from "@misty-ui/desktop";

export function useBrowserFind(owner: string, id: string, enabled: boolean, scopeId?: string) {
  const key = enabled && id ? JSON.stringify([owner, id, scopeId]) : "";
  const [target, setTarget] = useState<{ key: string; focus: number }>();
  useLayoutEffect(() => {
    setTarget((old) => (old?.key === key ? old : undefined));
  }, [key]);

  const onFind = useCallback<BrowserFindProps["onFind"]>(
    (operation, query) =>
      invoke("browser_webview_find", {
        request: { id, ...(scopeId ? { scopeId } : {}), operation, query },
      }),
    [id, scopeId],
  );
  const open = key ? () => setTarget((old) => ({ key, focus: (old?.focus ?? 0) + 1 })) : undefined;
  const panel: BrowserFindProps | undefined =
    key && target?.key === key
      ? { focusRequest: target.focus, onFind, onClose: () => setTarget(undefined) }
      : undefined;
  return { open, panel };
}
