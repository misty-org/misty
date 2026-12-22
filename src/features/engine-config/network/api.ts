// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
// See NOTICE.

import { invoke } from "@/native/invoke";

export interface ProxySettings {
  enabled: boolean;
  url: string | null;
}

export interface ProxyStatus {
  enabled: boolean;
  url: string | null;
  reachable: boolean;
  error: string | null;
}

export const proxyAPI = {
  get: () => invoke<ProxySettings>("engine_proxy_get"),
  set: (enabled: boolean, url: string | null) =>
    invoke<ProxySettings>("engine_proxy_set", { enabled, url }),
  status: () => invoke<ProxyStatus>("engine_proxy_status"),
};
