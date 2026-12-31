/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_RELEASE_CHANNEL?: string;
  readonly VITE_MISTY_PUBLIC_URL?: string;
  readonly MISTY_APP_VERSION?: string;
}
