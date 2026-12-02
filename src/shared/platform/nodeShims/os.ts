import { desktopOs } from "@/shared/platform/desktop_os";
export const tmpdir = () => "/tmp";
export const platform = () => {
  const os = desktopOs();
  return os === "macos" ? "darwin" : "win32";
};
export const EOL = "\n";
export default { tmpdir, platform, EOL };
