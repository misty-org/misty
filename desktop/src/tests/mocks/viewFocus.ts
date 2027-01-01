import { useLayoutEffect } from "react";

/** Stands in for what `@app/windows` tells of a view's focus. A change shows with the next render. */
export const viewFocusMock = (focused: () => boolean) => ({
  useWorkspaceViewFocused: () => focused(),
  useWorkspaceViewShown: () => true,
  useWorkspaceViewFocusWatch: () => ({ now: focused, watch: () => () => undefined }),
  useWhileWorkspaceViewFocused(start: (() => () => void) | undefined) {
    const on = focused();
    useLayoutEffect(() => (on ? start?.() : undefined), [on, start]);
  },
});
