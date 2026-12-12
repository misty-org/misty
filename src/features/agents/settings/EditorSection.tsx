import { useEditorWordWrap } from "@/features/agents/context-panel/editor/editor_settings";
import { useComposerVim } from "@/features/agents/conversations/composer/controls/composer_vim";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { SwitchControl } from "@/features/settings/SettingsControls";

export function EditorSection() {
  const wordWrap = useEditorWordWrap((state) => state.value);
  const vimOn = useComposerVim((state) => state.on);
  return (
    <>
      <Row label="Word wrap" description="Wrap long lines in the Files code editor.">
        <SwitchControl
          checked={wordWrap}
          disabled={false}
          onChange={(next) => useEditorWordWrap.getState().set(next)}
        />
      </Row>
      <Row label="Vim mode in composer" description="Use Vim keybindings when drafting messages.">
        <SwitchControl
          checked={vimOn}
          disabled={false}
          onChange={(next) => useComposerVim.getState().toggle(next)}
        />
      </Row>
    </>
  );
}
