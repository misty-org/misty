import { useEffect, useRef, useState } from "react";
import { PaneLoading, Text } from "@misty-ui/desktop";
import { watchLivePicture, type LivePictureState } from "./livePicture";

/** An agent's page as it changes, filling its box. Its key is the page, so another page starts empty. */
export function LivePage({
  viewId,
  runId,
  label,
}: {
  viewId: string;
  runId?: string;
  label: string;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [state, setState] = useState<LivePictureState>("waiting");
  useEffect(() => {
    if (!canvas.current) return;
    return watchLivePicture({ canvas: canvas.current, viewId, runId, onState: setState });
  }, [viewId, runId]);
  return (
    <div className="relative size-full">
      <canvas ref={canvas} role="img" aria-label={label} className="size-full object-contain" />
      {state === "live" ? null : (
        <div className="absolute inset-0 flex items-center justify-center">
          {state === "private" ? (
            <Text wrap size="caption" tone="muted">
              This page isn't shown here while a person uses it or signs in.
            </Text>
          ) : (
            <PaneLoading label="Waiting for the page" />
          )}
        </div>
      )}
    </div>
  );
}
