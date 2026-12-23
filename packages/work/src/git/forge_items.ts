/** The repository an issue or a pull request is in, from its address. */
export const itemRemote = (url: string, number: number) => {
  const [remote, rest] = url.split(/\/(?:-\/)?(?:issues|pull|merge_requests)\//);
  return remote && rest === String(number) ? remote : undefined;
};

/** Whether a check ran in the repository's own CI, so its jobs and their output can be read. */
export function readsCheckLog(remote: string, checkUrl: string) {
  if (!checkUrl.toLowerCase().startsWith(remote.toLowerCase() + "/")) return false;
  const path = checkUrl.slice(remote.length);
  return /^https:\/\/gitlab\.com\//i.test(remote)
    ? /^\/-\/pipelines\/[1-9]\d*$/.test(path)
    : /^\/actions\/runs\/[1-9]\d*(?:\/job\/[1-9]\d*)?$/.test(path);
}

export const rerunWords = {
  title: "Rerun this CI job?",
  body: (job: string, revision: string, viewer: string, provider: string) =>
    `${job} at ${revision.slice(0, 12)} will run as @${viewer}. ${provider === "GitHub" ? "GitHub can also run dependent jobs." : "GitLab will create a retry."}`,
  asked: "Rerun requested. Refresh checks to follow the new attempt.",
  unread:
    "Logs may still be processing, expired or restricted. Open the check or refresh the logs.",
  signIn: "Sign in to the provider’s CLI on the computer to rerun this job.",
  more: "Showing the first 100 jobs. Open the check for the full list.",
};
