import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { drawPdfPage, pdfPages } from "../../../modules/office";
import { FileTools, useToolsRoom } from "./FileTools";
import { PageList, type Page } from "./PageList";

export function PdfViewer({ uri, name, onProblem }: { uri: string; name: string; onProblem: (error: unknown) => void }) {
  const [pages, setPages] = useState<Page[]>();
  const [page, setPage] = useState(0);
  const room = useToolsRoom();
  useEffect(() => {
    let wanted = true;
    pdfPages(uri)
      .then((sizes) => wanted && setPages(sizes.map(([width, height]) => ({ width, height }))))
      .catch((error: unknown) => wanted && onProblem(error));
    return () => {
      wanted = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [uri]);
  const draw = useCallback((index: number, width: number, to: string) => drawPdfPage(uri, index, width, to), [uri]);
  if (!pages) return null;
  return (
    <View className="flex-1">
      <PageList pages={pages} name={name} draw={draw} label="Page" gap={9} room={room} onPage={setPage} />
      <FileTools words={`${Math.min(page + 1, pages.length)} of ${pages.length}`} />
    </View>
  );
}
