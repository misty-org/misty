import { useLocation, useNavigate } from "react-router-dom";
import { ArtifactsPage } from "@/features/spaces/artifacts/ArtifactsPage";
import { spaceArtifactsPath } from "@/features/spaces/artifacts/artifacts_route";
import { LibraryRail } from "./LibraryRail";
import { libraryAppById } from "./library_apps";

/** The Library: an icon rail of apps, and the page of whichever app is open. */
export function LibraryPage({ spaceId }: { spaceId: string }) {
  const location = useLocation();
  const navigate = useNavigate();
  const app = libraryAppById(new URLSearchParams(location.search).get("app"));
  const open = (id: string) =>
    navigate(
      id === "all" ? spaceArtifactsPath(spaceId) : `${spaceArtifactsPath(spaceId)}?app=${id}`,
    );
  const start = {
    id: "library-rail",
    label: "Library apps",
    width: 76,
    minWidth: 76,
    maxWidth: 76,
    keep: true,
    headerLine: false,
    content: <LibraryRail current={app.id} onPick={open} />,
  };
  return <ArtifactsPage spaceId={spaceId} start={start} docsOnly={app.id === "docs"} />;
}
