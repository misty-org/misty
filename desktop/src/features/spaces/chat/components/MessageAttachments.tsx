import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { Button, Surface } from "@misty/ui";
import { Paperclip } from "lucide-react";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { FileNameIcon } from "@/features/file-access";
import { spaceArtifactsPath } from "@/features/spaces/artifacts/artifacts_route";
import { useSpaceArtifacts } from "@/features/spaces/artifacts/use_space_artifacts";

interface MessageAttachmentsProps {
  message: SpaceMessage;
  spaceId: string;
}

export function MessageAttachments(props: MessageAttachmentsProps) {
  const { message } = props;
  const known = useSpaceArtifacts(props.spaceId).artifacts;
  const artifacts = (message.artifacts ?? []).map((artifact) => ({
    id: artifact.id,
    name: artifact.name ?? known.find((each) => each.id === artifact.id)?.name ?? "Artifact",
  }));

  return (
    <>
      {artifacts.length > 0 ? (
        <div className="mt-2 flex flex-wrap gap-1.5">
          {artifacts.map((artifact) => (
            <Button
              variant="secondary"
              size="sm"
              type="button"
              key={artifact.id}
              icon={<FileNameIcon name={artifact.name} />}
              onClick={() => requestOpenRoute(spaceArtifactsPath(props.spaceId, artifact.id))}
            >
              {artifact.name}
            </Button>
          ))}
        </div>
      ) : null}

      {(message.attachments?.length ?? 0) > 0 ? (
        <div className="mt-2 flex flex-wrap gap-1.5">
          {message.attachments?.map((attachment) => (
            <Surface
              tone="card"
              radius="md"
              className="inline-flex items-center gap-1 p-1 pl-2"
              key={attachment.id}
            >
              <Paperclip />
              <Button
                variant="quiet"
                size="sm"
                type="button"
                onClick={() =>
                  void spacesAPI.downloadAttachment(
                    props.spaceId,
                    attachment.id,
                    attachment.display_name,
                  )
                }
              >
                {attachment.display_name}
              </Button>
            </Surface>
          ))}
        </div>
      ) : null}
    </>
  );
}
