import { useAppStore } from "@/shell";

export function useDesktopFrameStyle() {
  const app = useAppStore((state) => state.app);
  return { app };
}
