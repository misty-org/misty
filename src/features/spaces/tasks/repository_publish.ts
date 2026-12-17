// T3 Code sourceControlActions publishRepository, scoped to the personal
// checkout in this window. MIT, Copyright (c) 2026 T3 Tools Inc. See NOTICE.
import {
  validPublishName,
  validPublishRemote,
  publicationURLs,
  type PublicationStatus,
  type PublishProvider,
  type RepositoryPublication,
  type RepositoryPublishHost,
} from "@misty/ui";
import { invoke } from "@/native/invoke";

export interface PublicationOwner {
  account: string;
  spaceId: string;
  folder: string;
  profile: string;
  windowId: string;
}

type Receipt = {
  status: Exclude<PublicationStatus, "stale">;
  branch: string;
  remoteName: string;
  remoteUrl: string;
  url: string;
};

// Never display raw CLI output, accept user-supplied hostnames or put account
// credentials into the review. A fresh provider read cannot change the review.
export function publicationSource(owner: PublicationOwner, branch: string, current: () => boolean) {
  const stale = () => Error("Reopen the original checkout.");
  const check = async (provider: PublishProvider) => {
    if (!current() || (provider !== "github" && provider !== "gitlab")) throw stale();
    const host = await invoke<RepositoryPublishHost>("repo_publish_host", { ...owner, provider });
    if (
      !current() ||
      host.provider !== provider ||
      host.host !== (provider === "github" ? "github.com" : "gitlab.com") ||
      typeof host.viewer !== "string" ||
      !validPublishName(host.viewer) ||
      !branch ||
      host.branch !== branch ||
      /[\p{Cc}\p{Cf}]/u.test(branch) ||
      !(host.head === null || (typeof host.head === "string" && /^[a-f0-9]{40}$/i.test(host.head)))
    )
      throw stale();
    return { provider, host: host.host, viewer: host.viewer, branch, head: host.head };
  };
  let attempted = false;
  const publish = async (review: RepositoryPublication): Promise<PublicationStatus> => {
    if (
      attempted ||
      !current() ||
      !validPublishName(review.name) ||
      !validPublishRemote(review.remoteName) ||
      (review.visibility !== "private" && review.visibility !== "public") ||
      (review.protocol !== "https" && review.protocol !== "ssh")
    )
      return "stale";
    attempted = true;
    const { expected, name, visibility, protocol, remoteName } = review;
    const latest = await check(expected.provider).catch(() => null);
    if (
      !current() ||
      !latest ||
      latest.host !== expected.host ||
      latest.viewer !== expected.viewer ||
      latest.branch !== expected.branch ||
      latest.head !== expected.head
    )
      return "stale";
    const receipt = await invoke<Receipt>("repo_publish_repository", {
      ...owner,
      expected,
      name,
      visibility,
      protocol,
      remoteName,
    }).catch(() => null);
    const urls = publicationURLs(review);
    if (
      !current() ||
      !receipt ||
      receipt.url !== urls.url ||
      receipt.remoteUrl !== urls.remoteUrl ||
      receipt.remoteName !== remoteName ||
      receipt.branch !== branch ||
      !["pushed", "remote_added", "created"].includes(receipt.status) ||
      (receipt.status === "pushed" && !expected.head)
    )
      return "unconfirmed";
    return receipt.status;
  };
  return { check, publish };
}
