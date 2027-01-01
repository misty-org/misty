import { useEffect, useState, type ReactNode } from "react";

export function DeferUntilIdle(props: { children: ReactNode }) {
  const [ready, setReady] = useState(false);
  useEffect(() => {
    if (ready) return;
    const reveal = () => setReady(true);
    if (typeof window.requestIdleCallback === "function") {
      const id = window.requestIdleCallback(reveal, { timeout: 2000 });
      return () => window.cancelIdleCallback(id);
    }
    const id = window.setTimeout(reveal, 300);
    return () => window.clearTimeout(id);
  }, [ready]);
  return ready ? <>{props.children}</> : null;
}
