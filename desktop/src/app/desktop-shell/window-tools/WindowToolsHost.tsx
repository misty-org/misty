import { useEffect, useLayoutEffect, useRef } from "react";
import { serveWindowTools } from "./serveWindowTools";
import type { Shown } from "./windowTools";

/** Serves this window's tools to agents. It loads after the window draws. */
export default function WindowToolsHost({ spaceId, buildScope }: Shown) {
  const here = useRef<Shown>({ spaceId, buildScope });
  useLayoutEffect(() => {
    here.current = { spaceId, buildScope };
  }, [spaceId, buildScope]);
  useEffect(() => serveWindowTools(() => here.current), []);
  return null;
}
