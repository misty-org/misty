import {
  Badge,
  BottomSheet,
  Button,
  ButtonPair,
  Field,
  GroupRow,
  Markdown,
  Notice,
  OptionRow,
  RowGroup,
  SectionHeading,
  Spinner,
  Text,
} from "@misty-ui/mobile";
import { BookOpen, ExternalLink } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useCalendar } from "@/model/calendarStore";
import { useChats } from "@/model/chatStore";
import { useLoaded } from "@/model/loaded";
import { openWebLink } from "@/model/webLink";

/** A private page a Bot wrote. It reaches a Space only when its owner puts a copy in that Space's Library. */
export function PageSheet({
  open,
  pageId,
  onClose,
}: {
  open: boolean;
  pageId?: string;
  onClose: () => void;
}) {
  const page = useCalendar((state) => (pageId ? state.pagesById[pageId] : undefined));
  const { spaces, spaceId: here } = useChats();
  const { problem: missing, reload } = useLoaded(open && pageId ? pageId : "", () =>
    useCalendar.getState().loadPage(pageId ?? ""),
  );
  const { doing, problem, setProblem, run } = useDoing();
  const [publishing, setPublishing] = useState(false);
  const [spaceId, setSpaceId] = useState<string>();
  const [name, setName] = useState("");
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setPublishing(false);
      setProblem(undefined);
    }
  }
  const target = spaceId ?? (here || undefined);

  const publish = () =>
    run("publish", async () => {
      if (!page || !target) return;
      await useCalendar.getState().addPageToLibrary(page.id, target, name.trim() || undefined);
      setPublishing(false);
    });

  if (publishing && page)
    return (
      <BottomSheet
        full
        open={open}
        onClose={onClose}
        title="Add private page to Space Library?"
        footer={
          <ButtonPair className="px-3 pt-2">
            <Button
              size="lg"
              variant="quiet"
              label="Cancel"
              disabled={Boolean(doing)}
              onPress={() => setPublishing(false)}
            />
            <Button
              size="lg"
              variant="primary"
              label="Add to Library"
              busy={Boolean(doing)}
              disabled={!target}
              onPress={() => void publish()}
            />
          </ButtonPair>
        }
      >
        <View className="gap-3">
          {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
          <Text tone="muted" className="px-4">
            Publishing copies this private page into the chosen Space's Library so teammates in that
            Space can read it.
          </Text>
          <View className="px-3">
            <Field
              label="Library file name"
              value={name}
              autoCapitalize="none"
              onChangeText={setName}
            />
          </View>
          <SectionHeading title="Target Space" />
          <View accessibilityRole="radiogroup" accessibilityLabel="Target Space">
            {spaces.map((space) => (
              <OptionRow
                key={space.id}
                label={space.name}
                selected={space.id === target}
                onPress={() => setSpaceId(space.id)}
              />
            ))}
          </View>
        </View>
      </BottomSheet>
    );

  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title={page?.title ?? "Private page"}
      footer={
        page ? (
          <View className="px-3 pt-2">
            <Button
              size="lg"
              variant="secondary"
              icon={BookOpen}
              label={page.published_artifact_id ? "Add to Library again" : "Add to Library"}
              disabled={!spaces.length}
              onPress={() => {
                setName(`${page.title}.md`);
                setPublishing(true);
              }}
            />
          </View>
        ) : undefined
      }
    >
      {page ? (
        <View className="gap-4 pb-4">
          {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
          <View className="flex-row flex-wrap items-center gap-1.5 px-4">
            <Badge
              label={page.published_artifact_id ? "In Library" : "Private page"}
              tone={page.published_artifact_id ? "green" : undefined}
            />
            {page.taint_outside ? <Badge label="From outside" tone="amber" /> : null}
          </View>
          <View className="px-4">
            {page.body ? <Markdown text={page.body} /> : <Text tone="muted">Empty page.</Text>}
          </View>
          {page.sources.length ? (
            <>
              <SectionHeading title="Sources" count={page.sources.length} />
              <RowGroup>
                {page.sources.map((source, at) => (
                  <GroupRow
                    key={`${source.url}-${at}`}
                    icon={ExternalLink}
                    label={source.title || source.url}
                    line={source.title ? source.url : undefined}
                    lines={2}
                    acts
                    onPress={() => void run("link", () => openWebLink(source.url))}
                  />
                ))}
              </RowGroup>
            </>
          ) : null}
          {page.not_checked.length ? (
            <>
              <SectionHeading title="Not checked" count={page.not_checked.length} />
              <View className="gap-1 px-4">
                {page.not_checked.map((line, at) => (
                  <Text key={at} size="meta" tone="muted">
                    {line}
                  </Text>
                ))}
              </View>
            </>
          ) : null}
        </View>
      ) : missing ? (
        <Notice
          tone="error"
          message={missing}
          action={{ label: "Try again", onPress: reload }}
          className="mx-3"
        />
      ) : (
        <View className="items-center py-8">
          <Spinner label="Opening the page" />
        </View>
      )}
    </BottomSheet>
  );
}
