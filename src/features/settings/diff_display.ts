// Diff toolbar settings shared by T3 turn reviews and Orca repository diffs.
import { useState } from "react";
import { notify, type DiffDisplay } from "@misty/ui";
import { useDevicePreferences } from "./device-preferences/store";
import { resolveSetting } from "./device-preferences/setting_resolution";

type DisplayValues = Pick<
  DiffDisplay,
  "layout" | "wrap" | "hideWhitespace" | "filesCollapsed" | "colorScheme"
>;

export function diffDisplayValues(diffs: unknown): DisplayValues {
  const values = (diffs ?? {}) as Record<string, unknown>;
  return {
    layout: values.layout === "split" || values.layout === "unified" ? values.layout : "auto",
    wrap: values.wrap === true,
    hideWhitespace: values.ignore_whitespace === true,
    filesCollapsed: values.files_collapsed === true,
    colorScheme: values.color_scheme === "blue-orange" ? "blue-orange" : "red-green",
  };
}

const fields = ["layout", "wrap", "ignore_whitespace", "files_collapsed", "color_scheme"] as const;

export function useDiffDisplay(): DiffDisplay {
  const ready = useDevicePreferences((store) => store.ready);
  const state = useDevicePreferences((store) => store.state);
  const edit = useDevicePreferences((store) => store.edit);
  // Keep review controls available while local device settings are loading.
  const [session, setSession] = useState<Record<string, unknown>>({});
  const values =
    ready && state
      ? Object.fromEntries(
          fields.map((key) => [key, resolveSetting(state, "app.diffs." + key).value]),
        )
      : session;
  function save(key: (typeof fields)[number], value: string | boolean) {
    if (!ready) {
      setSession((previous) => ({ ...previous, [key]: value }));
      return;
    }
    void edit("app.diffs." + key, value, { stage: true }).catch(() =>
      notify({ message: "Couldn’t save the diff preference.", tone: "error" }),
    );
  }
  return {
    ...diffDisplayValues(values),
    onLayoutChange: (value) => save("layout", value),
    onWrapChange: (value) => save("wrap", value),
    onHideWhitespaceChange: (value) => save("ignore_whitespace", value),
  };
}
