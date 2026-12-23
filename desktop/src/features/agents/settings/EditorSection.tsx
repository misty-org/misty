import { useEditorWordWrap } from "@/features/agents/context-panel/editor/editor_settings";
import { OpenRouterSettingsSection } from "@/features/editor";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { SwitchControl } from "@/features/settings/SettingsControls";

export function EditorSection() {
  const wordWrap = useEditorWordWrap((state) => state.value);
  return (
    <>
      <Row label="Word wrap" description="Wrap long lines in the Files code editor.">
        <SwitchControl
          checked={wordWrap}
          disabled={false}
          onChange={(next) => useEditorWordWrap.getState().set(next)}
        />
      </Row>
      <OpenRouterSettingsSection />
    </>
  );
}
