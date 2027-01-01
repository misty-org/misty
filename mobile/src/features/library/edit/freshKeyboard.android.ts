import { requireNativeModule } from "expo";
import { useCallback, useLayoutEffect, useRef } from "react";

const keyboard = requireNativeModule<{ restart(): Promise<void> }>("MistyKeyboard");

/** An unfinished word belongs to the keyboard here. In a field that has other words by now, it would be typed a second time. */
export function useFreshKeyboard(shown: string) {
  const known = useRef(shown);
  useLayoutEffect(() => {
    if (shown === known.current) return;
    known.current = shown;
    void keyboard.restart();
  });
  return useCallback((heard: string) => void (known.current = heard), []);
}
