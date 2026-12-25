import { useEffect, useId, useMemo, useRef, useState, type ReactNode } from "react";
import { call, type Field, type Line, type Person, type Statement, type Visit, type Whole } from "./api";
import { arrows, Confirm, DocumentState, Excerpt, useAction, useData, useShell } from "./parts";
import { PersonDialog } from "./pages/People";
import { VisitDialog } from "./pages/Visits";
import { day, explain, kindName, kinds, moment, readings, size } from "./words";

interface Drawn {
  pages: number;
  picture: string;
}
/** The last few pages drawn. Emptied when Salus locks. */
const pictures = new Map<string, Promise<Drawn>>();
export const forgetPictures = () => pictures.clear();

function draw(id: number, number: number, width: number): Promise<Drawn> {
  const key = `${id}/${number}/${width}`;
  let drawn = pictures.get(key);
  if (!drawn) {
    drawn = call<Drawn>("page", { id, number, width });
    drawn.catch(() => pictures.delete(key));
    pictures.set(key, drawn);
    if (pictures.size > 12) pictures.delete(pictures.keys().next().value!);
  }
  return drawn;
}

const hasPicture = (d: Whole) =>
  (d.media === "application/pdf" || d.media.startsWith("image/")) && ["read", "no_text"].includes(d.reading);

/** Marks the searched words, much as the core matches them. */
function marked(text: string, find: string): ReactNode {
  const words = find.match(/[\p{L}\p{N}]+/gu) ?? [];
  if (!words.length) return text;
  const pattern = new RegExp(`(?<![\\p{L}\\p{N}])(${words.join("|")})`, "giu");
  return <Excerpt text={text.replace(pattern, "\u0002$1\u0003")} />;
}

export interface Look {
  page: number;
  /** Grows with each request, so that the same page can be asked for twice. */
  asked: number;
}

function Viewer({ doc, look, find }: { doc: Whole; look: Look; find: string }) {
  const { tell } = useShell();
  const [page, setPage] = useState(look.page);
  const [as, setAs] = useState<"page" | "words">(hasPicture(doc) ? "page" : "words");
  const [large, setLarge] = useState(false);
  const [drawn, setDrawn] = useState<Drawn & { page: number }>();
  const [failed, setFailed] = useState(false);
  const paper = useRef<HTMLDivElement>(null);
  useEffect(() => setPage(look.page), [look]);
  useEffect(() => {
    if (as !== "page") return;
    let current = true;
    setFailed(false);
    draw(doc.id, page, large ? 2200 : 1640).then(
      (d) => current && setDrawn({ ...d, page }),
      () => current && setFailed(true),
    );
    return () => {
      current = false;
    };
  }, [doc.id, page, large, as]);
  useEffect(() => {
    paper.current?.scrollTo(0, 0);
  }, [page, as]);
  const pages = Math.max(1, doc.pages);
  const turn = (by: number) => setPage((p) => Math.min(pages, Math.max(1, p + by)));
  const words = doc.text.some((t) => t.trim());
  const note = readings[doc.reading];

  return (
    <section
      className="viewer"
      aria-label="Document"
      onKeyDown={(e) => {
        if (e.key === "PageDown") turn(1);
        else if (e.key === "PageUp") turn(-1);
        else return;
        e.preventDefault();
      }}
    >
      <div className="bar">
        {hasPicture(doc) && words && (
          <div className="choice">
            <button aria-pressed={as === "page"} onClick={() => setAs("page")}>
              Page
            </button>
            <button aria-pressed={as === "words"} onClick={() => setAs("words")}>
              Text
            </button>
          </div>
        )}
        <span className="gap" />
        {as === "page" && pages > 1 && (
          <>
            <button onClick={() => turn(-1)} disabled={page === 1} aria-label="Previous page">
              ‹
            </button>
            <span aria-live="polite">
              Page {page} of {pages}
            </span>
            <button onClick={() => turn(1)} disabled={page === pages} aria-label="Next page">
              ›
            </button>
          </>
        )}
        {as === "page" && <button onClick={() => setLarge(!large)}>{large ? "Fit" : "Larger"}</button>}
        <button
          onClick={() =>
            call("save_original", { id: doc.id }).then(
              () => tell("Saved. That copy is not encrypted."),
              (e) => tell(explain(e)),
            )
          }
        >
          Save a copy
        </button>
      </div>
      <div className="paper" ref={paper} tabIndex={0} role="region" aria-label="Pages">
        {as === "page" ? (
          failed ? (
            <div className="empty">
              <h2>This page cannot be shown</h2>
              <p>The original is still in Salus. Save a copy to open it in another program.</p>
            </div>
          ) : (
            drawn && (
              <img
                className={[large && "large", drawn.page !== page && "old"].filter(Boolean).join(" ") || undefined}
                src={drawn.picture}
                alt={`Page ${drawn.page} of ${doc.title}. ${words ? "The Text button shows its words." : "It has no readable text."}`}
              />
            )
          )
        ) : words ? (
          doc.text.map((text, i) => (
            <div className="words" key={i}>
              {doc.text.length > 1 && <h3>Page {i + 1}</h3>}
              {marked(text.trim(), find)}
            </div>
          ))
        ) : (
          <div className="empty">
            <h2>Nothing to show</h2>
            <p>{note}</p>
          </div>
        )}
      </div>
    </section>
  );
}


/** One value, saved when the person leaves it. */
function Editable(props: {
  label: string;
  value: string;
  type?: "text" | "date" | "area";
  options?: [string, string][];
  extra?: [string, () => void];
  onSave(value: string): void;
}) {
  const id = useId();
  const [value, setValue] = useState(props.value);
  useEffect(() => setValue(props.value), [props.value]);
  const save = () => value !== props.value && props.onSave(value);
  return (
    <div className="field">
      <label htmlFor={id}>{props.label}</label>
      {props.options ? (
        <select
          id={id}
          value={props.value}
          onChange={(e) => (e.target.value === "+" ? props.extra?.[1]() : props.onSave(e.target.value))}
        >
          <option value="">Not set</option>
          {props.options.map(([v, name]) => (
            <option key={v} value={v}>
              {name}
            </option>
          ))}
          {props.extra && <option value="+">{props.extra[0]}</option>}
        </select>
      ) : props.type === "area" ? (
        <textarea id={id} rows={3} value={value} onChange={(e) => setValue(e.target.value)} onBlur={save} />
      ) : (
        <input
          id={id}
          type={props.type ?? "text"}
          value={value}
          max={props.type === "date" ? "9999-12-31" : undefined}
          spellCheck={false}
          onChange={(e) => setValue(e.target.value)}
          onBlur={save}
          onKeyDown={(e) => e.key === "Enter" && save()}
        />
      )}
    </div>
  );
}

function Evidence({ all, field, value, onPage }: { all: Statement[]; field: Field; value: string; onPage(p: number): void }) {
  const last = all.findLast((s) => s.field === field);
  if (!last || !value) return <p className="evidence" />;
  if (last.origin === "you") return <p className="evidence">Entered by you</p>;
  if (!last.page) return <p className="evidence">From the file name</p>;
  return (
    <p className="evidence">
      <button className="link" onClick={() => onPage(last.page!)}>
        Read on page {last.page}
        {last.quote && `: “${last.quote}”`}
      </button>
    </p>
  );
}

function About({ doc, onPage, onOther }: { doc: Whole; onPage(p: number): void; onOther(id: number): void }) {
  const { changed, fail, tell } = useShell();
  const [busy, run] = useAction();
  const people = useData<Person[]>("people") ?? [];
  const visits = useData<Visit[]>("visits") ?? [];
  const [dialog, setDialog] = useState<"remove" | "person" | "visit">();
  const set = (field: Field, value: string) =>
    call("change_document", { id: doc.id, field, value }).then(changed, (e) => {
      changed();
      fail(e);
    });
  const of = (field: Field, value: string) => (
    <Evidence all={doc.statements} field={field} value={value} onPage={onPage} />
  );
  const text = (id: number | null) => (id === null ? "" : String(id));
  return (
    <section className="about" aria-label="Details">
      {!doc.filed && (
        <div className="actions">
          <button
            className="main"
            disabled={busy}
            onClick={() =>
              run(async () => {
                await call("file_documents", { ids: [doc.id] });
                tell("Filed in the document library.");
                changed();
              })
            }
          >
            File document
          </button>
        </div>
      )}
      {doc.same_text_as && (
        <div className="notice">
          <p>
            Has the same text as{" "}
            <button className="link" onClick={() => onOther(doc.same_text_as!)}>
              {doc.twin_title}
            </button>
            , though the file itself differs. Keep both, or remove one.
          </p>
        </div>
      )}
      {readings[doc.reading] && (
        <div className="notice">
          <p>{readings[doc.reading]}</p>
        </div>
      )}
      <Editable label="Title" value={doc.title} onSave={(v) => (v.trim() ? set("title", v) : changed())} />
      {of("title", doc.title)}
      <Editable label="Date" type="date" value={doc.date} onSave={(v) => set("date", v)} />
      {of("date", doc.date)}
      <Editable label="Kind" value={doc.kind} options={kinds} onSave={(v) => set("kind", v)} />
      {of("kind", doc.kind)}
      <Editable
        label="Person"
        value={text(doc.person_id)}
        options={people.map((p) => [String(p.id), p.name])}
        extra={["Add someone…", () => setDialog("person")]}
        onSave={(v) => set("person", v)}
      />
      {of("person", text(doc.person_id))}
      <Editable
        label="Visit"
        value={text(doc.visit_id)}
        options={visits.map((v) => [String(v.id), [day(v.date), v.person ?? v.reason].filter(Boolean).join(", ")])}
        extra={["Add a visit…", () => setDialog("visit")]}
        onSave={(v) => set("visit", v)}
      />
      <p className="evidence">
        {doc.visit_id !== null &&
          (doc.statements.findLast((s) => s.field === "visit")?.origin === "you"
            ? "Entered by you"
            : "Same date and person as this visit")}
      </p>
      <Editable label="Your note" type="area" value={doc.note} onSave={(v) => set("note", v)} />
      <hr />
      <dl className="facts">
        <dt>Original</dt>
        <dd>{doc.original_name}</dd>
        <dt>Size</dt>
        <dd>
          {size(doc.size)}
          {doc.pages > 1 && `, ${doc.pages} pages`}
        </dd>
        <dt>Added</dt>
        <dd>
          {moment(doc.added_at)}
          {doc.source === "folder" && ", from the import folder"}
        </dd>
        <dt>In vault</dt>
        <dd>{doc.in_vault ? "Yes" : "Not yet"}</dd>
      </dl>
      <div className="actions">
        {doc.filed && (
          <button onClick={() => run(async () => (await call("unfile_document", { id: doc.id }), changed()))}>
            Back to inbox
          </button>
        )}
        <button className="danger" onClick={() => setDialog("remove")}>
          Remove
        </button>
      </div>
      {dialog === "remove" && (
        <Confirm
          title={`Remove “${doc.title}”?`}
          act="Remove"
          onClose={() => setDialog(undefined)}
          onYes={() => run(async () => (await call("remove_document", { id: doc.id }), changed()))}
        >
          <p>
            The document, its details and its vault copy are removed. Older backups still have it. There is no undo.
          </p>
        </Confirm>
      )}
      {dialog === "person" && (
        <PersonDialog onClose={() => setDialog(undefined)} onSaved={(id) => set("person", String(id))} />
      )}
      {dialog === "visit" && (
        <VisitDialog
          first={{ date: doc.date, person_id: doc.person_id }}
          onClose={() => setDialog(undefined)}
          onSaved={(id) => set("visit", String(id))}
        />
      )}
    </section>
  );
}

export function LineButton({ line, chosen, onChoose, children }: { line: Line; chosen: boolean; onChoose(): void; children?: ReactNode }) {
  return (
    <button aria-pressed={chosen} onClick={onChoose}>
      <b>{line.title}</b>
      <small>{[day(line.date), line.person ?? kindName(line.kind)].filter(Boolean).join(", ")}</small>
      {children}
      <DocumentState line={line} />
    </button>
  );
}

/** A list of documents beside the chosen one. */
export function Browse(props: {
  top?: ReactNode;
  lines: Line[];
  chosen: number | undefined;
  onChoose(id: number, page?: number): void;
  at?: number;
  find?: string;
  under?(line: Line): ReactNode;
  grouped?: boolean;
  none: ReactNode;
}) {
  const { lines, chosen, find = "" } = props;
  const loaded = useData<Whole>("document", { id: chosen ?? 0 });
  const doc = loaded?.id === chosen ? loaded : undefined;
  const [look, setLook] = useState<Look>({ page: props.at ?? 1, asked: 0 });
  useEffect(() => setLook((l) => ({ page: props.at ?? 1, asked: l.asked + 1 })), [chosen, props.at]);
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: "nearest" });
  }, [chosen, lines.length]);
  const groups = useMemo(() => {
    const all: [string, Line[]][] = [];
    for (const line of lines) {
      const year = props.grouped ? line.date.slice(0, 4) || "No date" : "";
      if (all.at(-1)?.[0] === year) all.at(-1)![1].push(line);
      else all.push([year, [line]]);
    }
    return all;
  }, [lines, props.grouped]);
  return (
    <div className="browse">
      <div className="side">
        {props.top}
        <div className="list" ref={list} onKeyDown={arrows}>
          {!lines.length && props.none}
          {groups.flatMap(([year, some]) => [
            year && <h2 key={`y${year}`}>{year}</h2>,
            ...some.map((line) => (
              <LineButton key={line.id} line={line} chosen={line.id === chosen} onChoose={() => props.onChoose(line.id)}>
                {props.under?.(line)}
              </LineButton>
            )),
          ])}
        </div>
      </div>
      {doc ? (
        <>
          <Viewer key={doc.id} doc={doc} look={look} find={find} />
          <About
            key={`a${doc.id}`}
            doc={doc}
            onPage={(page) => setLook((l) => ({ page, asked: l.asked + 1 }))}
            onOther={props.onChoose}
          />
        </>
      ) : (
        <div />
      )}
    </div>
  );
}

