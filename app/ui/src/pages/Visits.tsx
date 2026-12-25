import { useEffect, useState } from "react";
import { call, type Line, type Person, type Updates, type Visit } from "../api";
import { arrows, Confirm, Dialog, DocumentState, Empty, Form, Heading, Input, useAction, useData, useShell } from "../parts";
import { day, kindName, many, today } from "../words";
import { VisitUpdate } from "./Updates";

type Entry = Pick<Visit, "date" | "time" | "person_id" | "reason" | "note"> & { id?: number };

export function VisitDialog(props: { first?: Partial<Entry>; onClose(): void; onSaved?(id: number): void }) {
  const { changed } = useShell();
  const people = useData<Person[]>("people") ?? [];
  const [v, setV] = useState<Entry>({ date: "", time: "", person_id: null, reason: "", note: "", ...props.first });
  return (
    <Dialog title={v.id ? "Edit visit" : "Add a visit"} onClose={props.onClose}>
      <Form
        act="Save"
        disabled={!v.date}
        onCancel={props.onClose}
        onSend={async () => {
          const id = await call<number>("save_visit", v);
          changed();
          props.onSaved?.(id);
          props.onClose();
        }}
      >
        <div className="pair">
          <Input label="Date" type="date" max="9999-12-31" value={v.date} onChange={(date) => setV({ ...v, date })} required autoFocus />
          <Input label="Time, if you know it" type="time" value={v.time} onChange={(time) => setV({ ...v, time })} />
          <div className="field full">
            <label htmlFor="visit-person">Person</label>
            <select
              id="visit-person"
              value={v.person_id ?? ""}
              onChange={(e) => setV({ ...v, person_id: e.target.value ? Number(e.target.value) : null })}
            >
              <option value="">Not set</option>
              {people.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
          </div>
        </div>
        <Input label="Reason" value={v.reason} onChange={(reason) => setV({ ...v, reason })} hint="Updates for your primary care physician use it." />
        <Input label="Your note" lines={4} value={v.note} onChange={(note) => setV({ ...v, note })} hint="Private. No update uses it." />
      </Form>
    </Dialog>
  );
}

export const DocumentRow = ({ line }: { line: Line }) => {
  const { go } = useShell();
  return (
    <button className="row" onClick={() => go(line.filed ? { page: "library", id: line.id } : { page: "inbox", id: line.id })}>
      <span className="when">{day(line.date)}</span>
      <div>
        <b>{line.title}</b>
        <small>{[kindName(line.kind), line.person].filter(Boolean).join(", ") || "No details yet"}</small>
      </div>
      <DocumentState line={line} />
    </button>
  );
};

export function Visits({ id }: { id?: number }) {
  const { changed, go } = useShell();
  const visits = useData<Visit[]>("visits");
  const documents = useData<Line[]>("documents") ?? [];
  const updates = useData<Updates>("updates", { today: today() });
  const [chosen, setChosen] = useState(id);
  const [dialog, setDialog] = useState<"add" | "edit" | "remove">();
  const [, run] = useAction();
  useEffect(() => {
    if (visits && !visits.some((v) => v.id === chosen)) setChosen(visits[0]?.id);
  }, [visits, chosen]);
  if (!visits) return null;
  const visit = visits.find((v) => v.id === chosen);
  const row = updates?.visits.find((v) => v.id === chosen);
  const own = documents.filter((d) => d.visit_id === chosen);
  const years = [...new Set(visits.map((v) => v.date.slice(0, 4)))];
  return (
    <>
      <Heading title="Visits" detail={visits.length > 0 && many(visits.length, "visit")}>
        {visits.length > 0 && <button onClick={() => setDialog("add")}>Add a visit</button>}
      </Heading>
      {!visits.length ? (
        <Empty title="No visits yet">
          <p>A visit brings together everything from one appointment: the summary, results, and your own notes.</p>
          <button className="main" onClick={() => setDialog("add")}>
            Add a visit
          </button>
        </Empty>
      ) : (
        <div className="browse two">
          <div className="side">
            <div className="list" onKeyDown={arrows}>
              {years.flatMap((year) => [
                <h2 key={year}>{year}</h2>,
                ...visits
                  .filter((v) => v.date.startsWith(year))
                  .map((v) => (
                    <button key={v.id} aria-pressed={v.id === chosen} onClick={() => setChosen(v.id)}>
                      <b>{v.person ?? (v.reason || "Visit")}</b>
                      <small>{[day(v.date), v.specialty].filter(Boolean).join(", ")}</small>
                      <small>{v.documents ? many(v.documents, "document") : "No documents"}</small>
                    </button>
                  )),
              ])}
            </div>
          </div>
          {visit && (
            <section className="whole" aria-label="Visit">
              <div className="heading">
                <div>
                  <h1>{[day(visit.date), visit.time].filter(Boolean).join(", ")}</h1>
                  <p className="quiet">
                    {visit.person ? (
                      <button className="link" onClick={() => go({ page: "people", id: visit.person_id! })}>
                        {visit.person}
                      </button>
                    ) : (
                      "No person set"
                    )}
                    {visit.specialty && `, ${visit.specialty}`}
                  </p>
                </div>
                <div className="actions">
                  <button onClick={() => setDialog("edit")}>Edit</button>
                  <button className="danger" onClick={() => setDialog("remove")}>
                    Remove
                  </button>
                </div>
              </div>
              <dl className="facts">
                <dt>Reason</dt>
                <dd>{visit.reason || "Not set"}</dd>
                <dt>Your note</dt>
                <dd>{visit.note || "None"}</dd>
              </dl>
              {row && <VisitUpdate row={row} pcp={updates!.recipient} />}
              <div className="block">
                <h2>Documents</h2>
                {own.map((d) => (
                  <DocumentRow key={d.id} line={d} />
                ))}
                {!own.length && <p className="quiet">Open a document and choose this visit in its details.</p>}
              </div>
            </section>
          )}
        </div>
      )}
      {(dialog === "add" || dialog === "edit") && (
        <VisitDialog
          first={dialog === "edit" ? visit : undefined}
          onClose={() => setDialog(undefined)}
          onSaved={setChosen}
        />
      )}
      {dialog === "remove" && visit && (
        <Confirm
          title="Remove this visit?"
          act="Remove"
          onClose={() => setDialog(undefined)}
          onYes={() => run(async () => (await call("remove_visit", { id: visit.id }), changed()))}
        >
          <p>Its reason and your note are removed. Its documents stay in the library.</p>
        </Confirm>
      )}
    </>
  );
}
