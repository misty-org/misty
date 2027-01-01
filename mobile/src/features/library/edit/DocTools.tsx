import {
  afterSheet,
  ActionSheet,
  BottomSheet,
  Button,
  ChoiceGroup,
  EditBar,
  EditBarGap,
  Icon,
  IconButton,
  OptionRow,
  Press,
  Stepper,
  SwatchRow,
  Text,
  TextField,
} from "@misty-ui/mobile";
import {
  ALargeSmall,
  Bold,
  ChevronDown,
  Image,
  IndentDecrease,
  IndentIncrease,
  Italic,
  Link,
  List,
  ListChecks,
  ListOrdered,
  Plus,
  SeparatorHorizontal,
  Strikethrough,
  Table2,
  Trash2,
  Underline,
} from "lucide-react-native";
import { useEffect, useState } from "react";
import { View } from "react-native";
import { docStyles, type DocWriting, type OfficeFile } from "../../../../modules/office";
import { highlights, inks } from "./colors";
import type { DocWriter } from "./docWriter";
import { pickPicture } from "./pictures";

type Step = "style" | "text" | "link" | "insert" | "table" | "tableOps";

/** EMU to a pixel, and the widest a new picture is: six inches. */
const pixel = 9525;
const widest = 5_486_400;

/** The styles worth offering first, and what each is called. A doc only lists the ones it has. */
const wanted = [
  "normal",
  "title",
  "subtitle",
  "heading 1",
  "heading 2",
  "heading 3",
  "heading 4",
  "quote",
  "intense quote",
  "caption",
];
const styleName = (name: string) =>
  /^normal$/i.test(name) ? "Normal text" : name.charAt(0).toUpperCase() + name.slice(1);

const tableRows = [
  ["insertRowAbove", "Add a row above"],
  ["insertRowBelow", "Add a row below"],
  ["insertColLeft", "Add a column to the left"],
  ["insertColRight", "Add a column to the right"],
  ["sortAsc", "Sort A to Z"],
  ["sortDesc", "Sort Z to A"],
  ["deleteRow", "Delete row"],
  ["deleteCol", "Delete column"],
  ["deleteTable", "Delete table"],
] as const;

/** What can be done to a doc's words, in the bar over the keyboard. */
export function DocTools({
  doc,
  writer,
  writing,
  onSheet,
}: {
  doc: OfficeFile<"docs">;
  writer: DocWriter;
  writing: DocWriting;
  onSheet: (open: boolean) => void;
}) {
  const { act, problem } = writer;
  const { format, link, inTable, object, start, end } = writing;
  const [step, setStep] = useState<Step>();
  const [styles, setStyles] = useState<string[]>([]);
  const [url, setUrl] = useState("");
  const [size, setSize] = useState({ rows: 3, cols: 3 });
  useEffect(() => {
    void docStyles(doc)
      .then(setStyles)
      .catch(() => undefined);
  }, [doc]);
  const open = (next: Step) => {
    setStep(next);
    onSheet(true);
  };
  const close = () => {
    setStep(undefined);
    onSheet(false);
  };
  const offered = wanted.flatMap(
    (name) => styles.find((style) => style.toLowerCase() === name) ?? [],
  );
  const style =
    offered.find((name) => name.toLowerCase() === format.style.toLowerCase()) ?? format.style;

  const addLink = async () => {
    const typed = url.trim();
    close();
    if (!typed) return void (link && act("setLink", { url: "" }));
    const to = /^(https?:|mailto:|tel:)/i.test(typed)
      ? typed
      : typed.includes("@") && !typed.includes("/")
        ? `mailto:${typed}`
        : `https://${typed}`;
    if (start === end && !link) {
      await act("type", { start, end, text: typed });
      await act("select", { start: end, end: end + typed.length });
    }
    await act("setLink", { url: to });
    // Writing goes on behind a new link, not over it.
    if (start === end && !link)
      await act("select", { start: end + typed.length, end: end + typed.length });
  };
  const addPicture = async () => {
    const picked = await pickPicture();
    if (!picked) return;
    const { picture, mime, width, height } = picked;
    const fit = Math.min(1, widest / (width * pixel));
    await act("insertImage", {
      picture,
      mime,
      widthEmu: Math.round(width * pixel * fit),
      heightEmu: Math.round(height * pixel * fit),
    });
  };
  const list = (kind: string) => ({
    active: format.list === kind,
    onPress: () => void act("toggleList", { kind }),
  });
  const toggle = (prop: "bold" | "italic" | "underline" | "strike") => ({
    active: format[prop],
    onPress: () => void act("toggleFormat", { prop }),
  });
  const footer = (
    <Button size="lg" variant="secondary" label="Done" onPress={close} className="mx-3 mt-2" />
  );
  return (
    <View className="border-t-[0.5px] border-charcoal-border pt-1">
      {problem ? (
        <Text size="meta" tone="danger" className="px-4 pt-1">
          {problem}
        </Text>
      ) : null}
      <EditBar label="Formatting">
        {object ? (
          <Button
            label="Delete"
            icon={Trash2}
            variant="danger"
            onPress={() => void act("deleteObject")}
          />
        ) : (
          <>
            <Press
              accessibilityLabel={`Style, ${styleName(style)}`}
              className="min-h-8 flex-row items-center gap-1 rounded-lg px-2"
              onPress={() => open("style")}
            >
              <Text weight="medium" oneLine className="max-w-28">
                {styleName(style)}
              </Text>
              <ChevronMark />
            </Press>
            <IconButton
              label="Text size, alignment and color"
              icon={ALargeSmall}
              onPress={() => open("text")}
            />
            <EditBarGap />
            <IconButton label="Bold" icon={Bold} {...toggle("bold")} />
            <IconButton label="Italic" icon={Italic} {...toggle("italic")} />
            <IconButton label="Underline" icon={Underline} {...toggle("underline")} />
            <IconButton label="Strikethrough" icon={Strikethrough} {...toggle("strike")} />
            <EditBarGap />
            <IconButton label="Bullets" icon={List} {...list("bullet")} />
            <IconButton label="Numbers" icon={ListOrdered} {...list("numbered")} />
            <IconButton label="Checklist" icon={ListChecks} {...list("checklist")} />
            <IconButton
              label="Less indent"
              icon={IndentDecrease}
              onPress={() => void act("adjustIndent", { deltaTwips: -720 })}
            />
            <IconButton
              label="More indent"
              icon={IndentIncrease}
              onPress={() => void act("adjustIndent", { deltaTwips: 720 })}
            />
            <EditBarGap />
            <IconButton
              label="Link"
              icon={Link}
              active={Boolean(link)}
              onPress={() => {
                setUrl(link ?? "");
                open("link");
              }}
            />
            {inTable ? (
              <IconButton label="Table" icon={Table2} active onPress={() => open("tableOps")} />
            ) : null}
            <IconButton label="Insert" icon={Plus} onPress={() => open("insert")} />
          </>
        )}
      </EditBar>
      <BottomSheet open={step === "style"} onClose={close} title="Style" footer={footer}>
        {offered.map((name) => (
          <OptionRow
            key={name}
            label={styleName(name)}
            selected={name.toLowerCase() === format.style.toLowerCase()}
            onPress={() => {
              close();
              void act("setStyle", { name });
            }}
          />
        ))}
      </BottomSheet>
      <BottomSheet open={step === "text"} onClose={close} title="Text" footer={footer}>
        <Stepper
          label="Size"
          value={format.size || 11}
          max={400}
          onChange={(points) => void act("setFontSize", { points })}
        />
        <View className="px-4 py-2">
          <ChoiceGroup
            label="Alignment"
            value={
              { left: "start", right: "end", both: "justify", "": "start" }[format.align] ??
              format.align
            }
            options={[
              { value: "start", label: "Left" },
              { value: "center", label: "Center" },
              { value: "end", label: "Right" },
              { value: "justify", label: "Justify" },
            ]}
            onChange={(align) => void act("setAlignment", { align })}
          />
        </View>
        <SwatchRow
          label="Color"
          value={format.color}
          swatches={inks.slice(1)}
          onChange={(hex) => void act("setTextColor", { hex: hex ?? "#000000" })}
        />
        <SwatchRow
          label="Highlight"
          value={
            highlights.flatMap((item) =>
              "color" in item && item.id === format.highlight ? item.color : [],
            )[0]
          }
          swatches={highlights}
          onChange={(color) =>
            void act("setHighlight", {
              name:
                highlights.find((item) => ("color" in item ? item.color : undefined) === color)
                  ?.id ?? "none",
            })
          }
        />
        <View className="pt-2">
          <OptionRow label="Clear formatting" onPress={() => void act("clearFormatting")} />
        </View>
      </BottomSheet>
      <BottomSheet
        open={step === "link"}
        onClose={close}
        title="Link"
        footer={
          <View className="mx-3 mt-2 flex-row gap-2">
            {link ? (
              <Button
                size="lg"
                variant="danger"
                label="Remove"
                className="flex-1"
                onPress={() => {
                  close();
                  void act("setLink", { url: "" });
                }}
              />
            ) : (
              <Button size="lg" label="Cancel" className="flex-1" onPress={close} />
            )}
            <Button
              size="lg"
              variant="primary"
              label={link ? "Change" : "Add"}
              disabled={!url.trim()}
              className="flex-1"
              onPress={() => void addLink()}
            />
          </View>
        }
      >
        <View className="px-4 py-1">
          <TextField
            label="Address"
            value={url}
            onChangeText={setUrl}
            autoFocus
            autoCapitalize="none"
            autoCorrect={false}
            keyboardType="url"
            returnKeyType="done"
            onSubmitEditing={() => void addLink()}
          />
        </View>
      </BottomSheet>
      <ActionSheet
        open={step === "insert"}
        onClose={close}
        label="Insert"
        rows={[
          { label: "Picture", icon: Image, onPress: () => afterSheet(addPicture) },
          { label: "Table", icon: Table2, onPress: () => afterSheet(() => open("table")) },
          {
            label: "Page break",
            icon: SeparatorHorizontal,
            onPress: () => void act("insertBreak", { kind: "page" }),
          },
        ]}
      />
      <BottomSheet
        open={step === "table"}
        onClose={close}
        title="Table"
        footer={
          <View className="mx-3 mt-2 flex-row gap-2">
            <Button size="lg" label="Cancel" className="flex-1" onPress={close} />
            <Button
              size="lg"
              variant="primary"
              label="Add"
              className="flex-1"
              onPress={() => {
                close();
                void act("insertTable", size);
              }}
            />
          </View>
        }
      >
        <Stepper
          label="Rows"
          value={size.rows}
          max={20}
          onChange={(rows) => setSize({ ...size, rows })}
        />
        <Stepper
          label="Columns"
          value={size.cols}
          max={12}
          onChange={(cols) => setSize({ ...size, cols })}
        />
      </BottomSheet>
      <ActionSheet
        open={step === "tableOps"}
        onClose={close}
        label="Table"
        rows={tableRows.map(([op, label]) => ({
          label,
          danger: op.startsWith("delete"),
          onPress: () => void act("tableOp", { op }),
        }))}
      />
    </View>
  );
}

function ChevronMark() {
  return <Icon icon={ChevronDown} color="cream-muted" size={13.5} />;
}
