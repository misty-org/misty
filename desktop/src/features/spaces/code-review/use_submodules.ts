import { useEffect, useState } from "react";
import { repositoryForgeAPI, type GitSubmoduleInfo } from "@/features/agents/project_repository";
import { rootRepository } from "./SubmodulePicker";

/** The checkout's submodules, and which of them the changes are read from. */
export function useSubmodules(checkout: string) {
  const [submodules, setSubmodules] = useState<GitSubmoduleInfo[]>([]);
  const [activeSubmodule, setActiveSubmodule] = useState<string>(rootRepository);

  useEffect(() => {
    let alive = true;
    setActiveSubmodule(rootRepository);
    void repositoryForgeAPI
      .submodules(checkout)
      .then((list) => {
        if (alive) setSubmodules(list);
      })
      .catch(() => {
        if (alive) setSubmodules([]);
      });
    return () => {
      alive = false;
    };
  }, [checkout]);

  return { submodules, activeSubmodule, setActiveSubmodule };
}
