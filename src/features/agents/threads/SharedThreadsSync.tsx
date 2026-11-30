import { useEffect } from "react";
import { startSharedThreadsSync } from "./shared_threads";

export function SharedThreadsSync() {
  useEffect(() => {
    return startSharedThreadsSync();
  }, []);
  return null;
}
