interface Window {
  __MISTY_AGENT_INPUT_GUARD__?: any;
  __MISTY_AGENT_INPUT_LOCKED__?: boolean;
  __MISTY_AGENT_INPUT_OBSERVER__?: MutationObserver;
  __MISTY_AGENT_NATIVE_INPUT_GUARD__?: boolean;
  __MISTY_APP_SHORTCUTS__?: Map<string, boolean>;
  __MISTY_FIND__?: any;
  __MISTY_PREVIEW_PICKED__?: any;
  __MISTY_PREVIEW__?: any;
  __MISTY_REPORT_BACKGROUND__?: () => void;
  __MISTY_SET_POINTER_TRACKING__?: (enabled: boolean) => void;
  __MISTY_SET_SHORTCUTS__?: (bindings: any) => void;
  __MISTY_SET_STATUS__?: (state: any) => void;
  __TAURI_INTERNALS__?: any;
  __mistyMedia?: any;
}
