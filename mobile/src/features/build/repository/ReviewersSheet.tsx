import {
  combineReviewers,
  isTeam,
  loginKey,
  reviewerCandidateKey,
  type ReviewerCatalog,
  type ReviewerPerson,
} from "@misty-ui/shared/review";
import { askApp } from "@misty/agent-kit/host/appRequests";
import type { ForgePullRequest } from "@misty/core/git/repositoryTypes";
import {
  Avatar,
  BottomSheet,
  Button,
  ButtonPair,
  Notice,
  OptionRow,
  SearchField,
  SectionHeading,
  Spinner,
  Text,
} from "@misty-ui/mobile";
import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { askWorkspace, useDoing } from "@/state/asked";
import { reasonOf } from "@/state/reason";
import { useWorkspace } from "./AskedPage";
import { providerOf } from "./forgeItem";

/** Asks people to review a pull request, or takes that back. */
export function ReviewersSheet({
  open,
  pull,
  headSha,
  workspaceId,
  onClose,
}: {
  open: boolean;
  pull: ForgePullRequest;
  headSha: string;
  workspaceId: string;
  onClose: () => void;
}) {
  const { computer } = useWorkspace(workspaceId);
  const [catalog, setCatalog] = useState<ReviewerCatalog>();
  const [unread, setUnread] = useState<string>();
  const [query, setQuery] = useState("");
  const { doing, problem, setProblem, run } = useDoing();
  const { number, url, author } = pull;
  const provider = providerOf(pull) ?? "GitHub";
  const computerId = computer?.id;
  const read = useCallback(
    async (before?: ReviewerCatalog) => {
      if (!computerId) return;
      setUnread(undefined);
      try {
        const page = (before?.page ?? 0) + 1;
        const found = await askApp(computerId, "pulls.reviewers", {
          workspace: workspaceId,
          number,
          url,
          headSha,
          page,
        });
        setCatalog(combineReviewers({ author, provider }, page, found, before));
      } catch (reason) {
        setCatalog(undefined);
        setUnread(reasonOf(reason));
      }
    },
    [author, computerId, headSha, number, provider, url, workspaceId],
  );
  useEffect(() => {
    if (!open) return;
    setCatalog(undefined);
    setQuery("");
    setProblem(undefined);
    void read();
  }, [open, read, setProblem]);
  const wanted = loginKey(query);
  const matches = (person: ReviewerPerson) => loginKey(person.login).includes(wanted);
  const asked = catalog?.requested.filter(matches) ?? [];
  const more = catalog?.candidates.filter(({ person }) => matches(person)) ?? [];
  const pick = (person: ReviewerPerson, page: number, action: "request" | "remove") => {
    const viewer = catalog?.viewer;
    if (!catalog || !viewer || doing) return;
    void run(reviewerCandidateKey(person), async () => {
      try {
        await askWorkspace(workspaceId, "pulls.reviewer", {
          number,
          url,
          headSha,
          change: { viewer, expected: catalog.requested, person, page, action },
        });
      } finally {
        await read();
      }
    });
  };
  const row = (person: ReviewerPerson, page: number, selected: boolean) => {
    const key = reviewerCandidateKey(person);
    return (
      <OptionRow
        key={key}
        many
        label={person.login}
        mark={<Avatar id={person.login} name={person.login} size="sm" />}
        detail={doing === key ? "Saving" : isTeam(person) ? "Team" : undefined}
        selected={selected}
        disabled={!catalog?.viewer || Boolean(doing)}
        onPress={() => pick(person, page, selected ? "remove" : "request")}
      />
    );
  };
  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title="Reviewers"
      footer={
        <ButtonPair className="px-3 pt-2">
          {[
            ...(catalog?.hasMore && catalog.page < 100
              ? [
                  <Button
                    key="more"
                    size="lg"
                    variant="quiet"
                    label="Load more"
                    disabled={Boolean(doing)}
                    onPress={() => void read(catalog)}
                  />,
                ]
              : []),
            <Button key="done" size="lg" variant="secondary" label="Done" onPress={onClose} />,
          ]}
        </ButtonPair>
      }
    >
      <SearchField
        label={catalog?.teamsAvailable ? "Find a person or team" : "Find a person"}
        value={query}
        onChangeText={setQuery}
        className="mx-3 mb-2"
      />
      {problem ? <Notice tone="error" message={problem} className="mx-3 mb-2" /> : null}
      {unread ? (
        <Notice
          tone="error"
          message={unread}
          action={{ label: "Try again", onPress: () => void read() }}
          className="mx-3"
        />
      ) : !catalog ? (
        <View className="items-center py-6">
          <Spinner label="Reading the reviewers" />
        </View>
      ) : (
        <>
          {catalog.viewer ? null : (
            <Notice
              message={`Sign in to ${provider} on the computer to ask for reviews.`}
              className="mx-3 mb-2"
            />
          )}
          {provider === "GitHub" && catalog.teamsAvailable === false ? (
            <Notice
              message="GitHub couldn’t list this repository’s teams. The ones already asked are still shown."
              className="mx-3 mb-2"
            />
          ) : null}
          {asked.length ? <SectionHeading title="Asked to review" /> : null}
          {asked.map((person) => row(person, 1, true))}
          {more.length ? <SectionHeading title="Can be asked" /> : null}
          {more.map(({ person, page }) => row(person, page, false))}
          {asked.length || more.length ? null : (
            <Text tone="muted" className="p-6 text-center">
              Nobody matches.
            </Text>
          )}
          {catalog.viewer ? (
            <Text size="meta" tone="muted" className="px-4 pt-3">
              They are asked by @{catalog.viewer.login}, and {provider} may notify them.
            </Text>
          ) : null}
        </>
      )}
    </BottomSheet>
  );
}
