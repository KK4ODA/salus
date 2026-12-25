import { useEffect, useMemo, useState } from "react";
import { call, type Line } from "../api";
import { Browse } from "../DocumentView";
import { Empty, Heading, useAction, useData, useShell } from "../parts";
import { many } from "../words";

const complete = (d: Line) => d.date !== "" && d.kind !== "" && !d.same_text_as;

/** What was imported and not yet looked over. */
export function Inbox({ id }: { id?: number }) {
  const { importFiles, importing, changed, tell, go } = useShell();
  const all = useData<Line[]>("documents");
  const [chosen, setChosen] = useState(id);
  const [busy, run] = useAction();
  const lines = useMemo(() => all?.filter((d) => !d.filed).sort((a, b) => b.id - a.id), [all]);
  const [place, setPlace] = useState(0);
  // After filing one, the next moves up into its place.
  useEffect(() => {
    if (!lines) return;
    const at = lines.findIndex((l) => l.id === chosen);
    if (at >= 0) setPlace(at);
    else setChosen(lines[Math.min(place, lines.length - 1)]?.id);
  }, [lines, chosen, place]);
  if (!lines) return null;
  const ready = lines.filter(complete);
  if (!lines.length) {
    return (
      <>
        <Heading title="Inbox" />
        <Empty title="The inbox is empty">
          <p>
            Imported files wait here until you have looked over what Salus read from them. PDF files, photos, plain text
            and records in XML can be shown. Other files are kept as they are.
          </p>
          <button className="main" onClick={importFiles} disabled={!!importing}>
            Import files
          </button>
        </Empty>
      </>
    );
  }
  return (
    <>
      <Heading title="Inbox" detail={`${many(lines.length, "document")} to look over`}>
        {ready.length > 1 && (
          <button
            disabled={busy}
            onClick={() =>
              run(async () => {
                const count = await call<number>("file_documents", { ids: ready.map((d) => d.id) });
                tell(`${many(count, "document")} filed in the document library.`);
                changed();
              })
            }
          >
            File {ready.length} complete ones
          </button>
        )}
      </Heading>
      <Browse
        lines={lines}
        chosen={chosen}
        onChoose={(other) =>
          lines.some((l) => l.id === other) ? setChosen(other) : go({ page: "library", id: other })
        }
        none={null}
      />
    </>
  );
}
