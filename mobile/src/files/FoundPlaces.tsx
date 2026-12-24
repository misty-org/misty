import { nameOf } from "@misty/work/files/workspace_files";
import type { CodePlace } from "@misty/work/project/lsp_replies";
import { documentPath } from "@misty/work/project/open_documents";
import { BottomSheet, ExplorerRow } from "@misty/ui-native";
import { useEffect, useState } from "react";
import { documents } from "@/editor/documents";
import { projectAt } from "@/editor/projects";
import { kindOf } from "@/library/kinds";

/** The word that starts at a place in a line. */
function wordAt(text: string, column: number): [number, number] {
  const word = /^[\p{L}\p{N}_$]+/u.exec(text.slice(column - 1))?.[0] ?? "";
  return [column - 1, column - 1 + word.length];
}

/** Where a definition or the uses of a name were found, each with its line as it is now. */
export function FoundPlaces({ project, title, places, onClose, onOpen }: { project: string; title?: string; places?: CodePlace[]; onClose: () => void; onOpen: (place: CodePlace) => void }) {
  const [lines, setLines] = useState<ReadonlyMap<string, readonly string[]>>(new Map());
  useEffect(() => {
    if (!places) return;
    let wanted = true;
    void (async () => {
      for (const relative of new Set(places.map((place) => place.relative))) {
        if (!relative || !wanted) continue;
        const open = documents.get(documentPath(project, relative))?.text;
        // The list still says where each is when a file can't be read.
        const text = open ?? (await projectAt(project).readFile(relative).then((file) => file.text, () => undefined));
        if (wanted && text) setLines((old) => new Map(old).set(relative, text.split("\n")));
      }
    })();
    return () => {
      wanted = false;
    };
  }, [places, project]);
  return (
    <BottomSheet full open={Boolean(places)} onClose={onClose} title={title}>
      {places?.map((place, index) => {
        const text = (place.relative && lines.get(place.relative)?.[place.line - 1]) || "";
        return (
          <ExplorerRow
            key={`${place.uri}:${place.line}:${place.column}`}
            name={place.relative ? nameOf(place.relative) : (place.uri.split("/").pop() ?? place.uri)}
            kind={kindOf(place.relative ?? place.uri)}
            folder={place.relative ? place.relative.split("/").slice(0, -1).join("/") : "Outside the project"}
            same={places[index - 1]?.uri === place.uri}
            found={{ line: place.line, text, highlight: wordAt(text, place.column) }}
            onPress={() => onOpen(place)}
          />
        );
      })}
    </BottomSheet>
  );
}
