import type { SourceControlToolStatus } from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";

/** Whether Git and the GitHub and GitLab commands work here. It says nothing about whose account they use. */
export async function readSourceControlTools(): Promise<SourceControlToolStatus> {
  const result = await invoke<SourceControlToolStatus>("repo_source_control_status");
  for (const name of ["git", "github", "gitlab"] as const) {
    const values = name === "git" ? ["available"] : ["verified"];
    if (![...values, "missing", "unverified", "timed-out"].includes(result[name])) throw Error();
  }
  return { git: result.git, github: result.github, gitlab: result.gitlab };
}
