import { invoke } from "@tauri-apps/api/core";
import { isMobileApp } from "@/shared/platform/mobile";

export function hasWebAuthSession(): boolean {
  return isMobileApp();
}

export async function openWebAuthSession(url: string): Promise<string | null> {
  try {
    const callback = await invoke<string>("plugin:auth-session|start", {
      authUrl: url,
      callbackUrlScheme: "misty",
    });
    return new URL(callback).searchParams.get("code") ?? "";
  } catch (error) {
    if (error === "user_cancelled") return null;
    throw new Error(typeof error === "string" ? error : "Could not open the Google sign-in sheet.");
  }
}
