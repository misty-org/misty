import { devicePlatform } from "@misty-ui/desktop";

/** This computer, as a chat's device picker names it. */
export function localPlatformInfo(): {
  platform: ReturnType<typeof devicePlatform>;
  label: string;
} {
  const raw =
    typeof navigator !== "undefined" ? `${navigator.platform} ${navigator.userAgent}` : "";
  const lower = raw.toLowerCase();
  if (lower.includes("mac")) return { platform: devicePlatform("macos"), label: "Mac" };
  if (lower.includes("win")) return { platform: devicePlatform("windows"), label: "Windows" };
  return { platform: devicePlatform("linux"), label: "Linux" };
}
