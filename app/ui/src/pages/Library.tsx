import { useDeferredValue, useEffect, useMemo, useState } from "react";
import type { Found, Line } from "../api";
import { Browse } from "../DocumentView";
import { Empty, Excerpt, Heading, useData, useShell } from "../parts";
import { kindName, many } from "../words";

/** Every document, narrowed by words and details. */
export function Library(props: { id?: number; at?: number; find?: string; year?: string }) {
  const { importFiles, importing } = useShell();
  const all = useData<Line[]>("documents");
  const [text, setText] = useState(props.find ?? "");
  const [kind, setKind] = useState("");
  const [person, setPerson] = useState("");
  const [year, setYear] = useState(props.year ?? "");
  const [chosen, setChosen] = useState<{ id?: number; at?: number }>({ id: props.id, at: props.at });
  const words = useDeferredValue(text.trim());
  const found = useData<Found>("search", { text: words, limit: 200 });

  const people = useMemo(
    () => [...new Map(all?.filter((d) => d.person_id).map((d) => [d.person_id!, d.person!]))].sort((a, b) => a[1].localeCompare(b[1])),
    [all],
  );
  const have = useMemo(
    () => ({
      kinds: [...new Set(all?.map((d) => d.kind))].sort((a, b) => kindName(a).localeCompare(kindName(b))),
      years: [...new Set(all?.map((d) => d.date.slice(0, 4)))].sort().reverse(),
    }),
    [all],
  );
  const hits = useMemo(() => new Map(found?.documents.map((h) => [h.document, h])), [found]);
  const lines = useMemo(() => {
    const order = [...hits.keys()];
    const some = (all ?? []).filter(
      (d) =>
        (!words || hits.has(d.id)) &&
        (!kind || d.kind === (kind === "-" ? "" : kind)) &&
        (!person || d.person_id === (person === "-" ? null : Number(person))) &&
        (!year || d.date.slice(0, 4) === (year === "-" ? "" : year)),
    );
    // The best match first when searching, otherwise the newest.
    return words
      ? some.sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id))
      : some.sort((a, b) => b.date.localeCompare(a.date) || b.id - a.id);
  }, [all, hits, words, kind, person, year]);
  const still = lines.some((l) => l.id === chosen.id);
  useEffect(() => {
    if (!still && lines[0]) setChosen({ id: lines[0].id, at: hits.get(lines[0].id)?.page ?? undefined });
  }, [still, lines, hits]);

  if (!all) return null;
  if (!all.length) {
    return (
      <>
        <Heading title="Document library" />
        <Empty title="No documents yet">
          <p>Import visit summaries, results, letters and scans. You can choose many files at once.</p>
          <button className="main" onClick={importFiles} disabled={!!importing}>
            Import files
          </button>
        </Empty>
      </>
    );
  }
  const narrowed = words || kind || person || year;
  return (
    <>
      <Heading
        title="Document library"
        detail={narrowed ? `${lines.length} of ${many(all.length, "document")}` : many(all.length, "document")}
      >
        {narrowed && (
          <button
            onClick={() => {
              setText("");
              setKind("");
              setPerson("");
              setYear("");
            }}
          >
            Show all
          </button>
        )}
      </Heading>
      <Browse
        lines={lines}
        grouped={!words}
        chosen={still ? chosen.id : undefined}
        at={chosen.at}
        find={words}
        onChoose={(id) => {
          if (!lines.some((l) => l.id === id)) {
            setText("");
            setKind("");
            setPerson("");
            setYear("");
          }
          setChosen({ id, at: words ? (hits.get(id)?.page ?? undefined) : undefined });
        }}
        under={(line) => {
          const hit = words && hits.get(line.id);
          return (
            hit && (
              <small className="excerpt">
                {hit.page && line.media === "application/pdf" && `Page ${hit.page}: `}
                <Excerpt text={hit.excerpt} />
                {hit.more > 0 && ` and ${many(hit.more, "more page")}`}
              </small>
            )
          );
        }}
        none={<p>Nothing matches. Scans and photos without text are found only by the details you entered.</p>}
        top={
          <div className="filters">
            <input
              type="search"
              placeholder="Words in the documents"
              aria-label="Search the documents"
              value={text}
              onChange={(e) => setText(e.target.value)}
            />
            <select className="full" aria-label="Kind" value={kind} onChange={(e) => setKind(e.target.value)}>
              <option value="">All kinds</option>
              {have.kinds.map((k) => (
                <option key={k} value={k || "-"}>
                  {kindName(k) || "No kind"}
                </option>
              ))}
            </select>
            <select aria-label="Person" value={person} onChange={(e) => setPerson(e.target.value)}>
              <option value="">Everyone</option>
              {people.map(([id, name]) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
              <option value="-">No person</option>
            </select>
            <select aria-label="Year" value={year} onChange={(e) => setYear(e.target.value)}>
              <option value="">All years</option>
              {have.years.map((y) => (
                <option key={y} value={y || "-"}>
                  {y || "No date"}
                </option>
              ))}
            </select>
          </div>
        }
      />
    </>
  );
}
