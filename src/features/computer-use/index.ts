// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong) and
// Freefall (MIT, Copyright (c) 2026 Walid Boulanouar).
export { ComputerUseButton } from "./ComputerUseButton";
export { ComputerUseSection } from "./ComputerUseSection";
export {
  ComputerUseOnboarding,
  isPermissionGranted,
  type ComputerUseOnboardingStep,
} from "./ComputerUseOnboarding";
export { WhisperSetupControls } from "./WhisperSetupControls";
export {
  computerUseAPI,
  desktopCopilotAPI,
  whisperServerAPI,
  type ComputerUseAppIdentity,
  type ComputerUsePermissionKind,
  type ComputerUsePermissions,
  type DesktopCopilotConfigPatch,
  type DesktopCopilotSnapshot,
  type MicrophonePermissionState,
  type ScreenRecordingCheck,
  type WhisperServerStatus,
} from "./computer_use_attachment";
