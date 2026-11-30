import { invoke } from "@/shared/platform/native_invoke";

export interface FootageShot {
  start: number;
  frame: string | null;
}

export interface FootageInfo {
  ready: boolean;
  duration: number | null;
  shots: FootageShot[] | null;
  proxy: string | null;
}

export const footageApi = {
  info: (path: string) => invoke<FootageInfo>("footage_info", { path }),
  findShots: (path: string) => invoke<void>("footage_find_shots", { path }),
  makeProxy: (path: string) => invoke<string>("footage_make_proxy", { path }),
  exportTimeline: (path: string) => invoke<string[]>("footage_export_timeline", { path }),
};
