import { useState } from "react";
import {
  call,
  type Archive,
  type CalendarEntry,
  type Line,
  type Person,
  type Recipient,
  type Settings,
  type Test,
  type Updates as Overview,
  type Visit,
  type VisitRow,
} from "../api";
import { Dialog, Empty, Form, Heading, Input, Tag, useAction, useData, useShell } from "../parts";
import { day, localDay, many, stages, styles, today } from "../words";

const OPEN = ["confirm", "documents", "ready", "draft", "approved", "handed", "news", "reply", "results", "unclear"];

const say = (v: Visit, more: Partial<Visit>) => {
  const { id, state, tell, discussed, changes, plan, for_pcp } = { ...v, ...more };
  return { id, state, tell, discussed, changes, plan, for_pcp, tests: "" };
};

function Stage({ row }: { row: VisitRow }) {
  const [is, words] = stages[row.stage];
  return (
    <>
      <Tag is={is}>{words}</Tag>
      {row.sent_on && (
        <>
          <br />
          <small>Marked sent by you, {day(row.sent_on)}</small>
        </>
      )}
    </>
  );
}

/** The most likely next step for a visit. */
function Next({ row, main }: { row: VisitRow; main?: boolean }) {
  const { go, changed } = useShell();
  const [busy, run] = useAction();
  const kind = main ? "main" : undefined;
  if (["ready", "documents", "news", "earlier"].includes(row.stage)) {
    return (
      <button
        className={kind}
        disabled={busy}
        onClick={() =>
          run(async () => {
            const id = await call<number>("update_start", { visit: row.id });
            changed();
            go({ page: "updates", id });
          })
        }
      >
        {row.stage === "news" ? "Prepare follow-up" : "Prepare update"}
      </button>
    );
  }
  if (["draft", "approved", "handed"].includes(row.stage)) {
    return (
      <button className={kind} onClick={() => go({ page: "updates", id: row.message_id! })}>
        Continue
      </button>
    );
  }
  return row.message_id ? <button onClick={() => go({ page: "updates", id: row.message_id! })}>Open update</button> : null;
}

/** Yes and No to a visit whose time has passed. */
function Happened({ visit }: { visit: Visit }) {
  const { changed } = useShell();
  const [busy, run] = useAction();
  const answer = (state: Visit["state"]) => run(async () => (await call("after_visit", say(visit, { state })), changed()));
  return (
    <div className="actions">
      <button disabled={busy} onClick={() => answer("happened")}>
        Yes
      </button>
      <button disabled={busy} onClick={() => answer("cancelled")}>
        No
      </button>
    </div>
  );
}

function TestState({ test }: { test: Test }) {
  const { changed } = useShell();
  const [busy, run] = useAction();
  if (test.result) return <Tag is="good">Result here</Tag>;
  if (!test.maybe) return <Tag is="plain">No result yet</Tag>;
  return (
    <button
      className="link"
      disabled={busy}
      onClick={() => run(async () => (await call("change_expected", { id: test.id, result: test.maybe!.id }), changed()))}
    >
      Is it “{test.maybe.title}”, {day(test.maybe.date)}? Yes, link it
    </button>
  );
}

export function Updates() {
  const { go, changed, tell, fail } = useShell();
  const u = useData<Overview>("updates", { today: today() });
  const people = useData<Person[]>("people") ?? [];
  const [all, setAll] = useState(false);
  const [dialog, setDialog] = useState<"preferences">();
  const [note, setNote] = useState<VisitRow>();
  const [calendar, setCalendar] = useState<{ entries: CalendarEntry[]; others: number }>();
  const [busy, run] = useAction();
  if (!u) return null;
  const unsure = u.visits.filter((v) => v.stage === "confirm");
  const shown = u.visits.filter((v) => (all ? true : OPEN.includes(v.stage) && v.stage !== "confirm"));
  const first = u.recipient ? shown.find((v) => ["handed", "approved", "draft", "news", "ready"].includes(v.stage)) : undefined;
  const pick = () =>
    call<{ entries: CalendarEntry[]; others: number }>("pick_calendar", { from: today(60) }).then(
      (c) => (c.entries.length ? setCalendar(c) : tell("Salus found no medical appointments in this file.")),
      fail,
    );
  return (
    <div className="page">
      <Heading
        title="Care coordination"
        detail={`Specialist visits, and what ${u.recipient?.name ?? "your primary care physician"} has been told`}
      >
        <button onClick={pick}>Import a calendar file</button>
        <button onClick={() => setDialog("preferences")}>Preferences</button>
      </Heading>
      {!u.recipient && (
        <div className="notice">
          <p>
            Salus does not know who your primary care physician is.{" "}
            <button className="link" onClick={() => go({ page: "people" })}>
              Set them in the care team
            </button>
            , and Salus can prepare updates for them.
          </p>
        </div>
      )}
      {unsure.length > 0 && (
        <section className="block">
          <h2>Did this visit happen?</h2>
          {unsure.map((v) => (
            <div className="row" key={v.id}>
              <span className="when">{day(v.date)}</span>
              <div>
                <b>{v.person}</b>
                <small>{v.specialty || v.reason || "The day has passed, and no summary is filed for it."}</small>
              </div>
              <Happened visit={v} />
            </div>
          ))}
        </section>
      )}
      {u.loose.length > 0 && (
        <section className="block">
          <h2>Summaries without a visit</h2>
          {u.loose.map((d) => (
            <div className="row" key={d.id}>
              <span className="when">{day(d.date)}</span>
              <div>
                <b>{d.person}</b>
                <small>{d.title}</small>
              </div>
              <div className="actions">
                <button onClick={() => go({ page: "library", id: d.id })}>Look at it</button>
                <button
                  disabled={busy}
                  onClick={() => run(async () => (await call("visit_of_document", { id: d.id }), changed()))}
                >
                  Add the visit
                </button>
              </div>
            </div>
          ))}
        </section>
      )}
      {!u.visits.length ? (
        <Empty title="No specialist visits yet">
          <p>Add a visit, or import a calendar file from Outlook or Google. When its summary is filed, Salus drafts the update.</p>
          <button className="main" onClick={() => go({ page: "visits" })}>
            Visits
          </button>
        </Empty>
      ) : (
        <section className="block">
          <div className="heading">
            <h2>Visits</h2>
            <div className="choice">
              <button aria-pressed={!all} onClick={() => setAll(false)}>
                Open
              </button>
              <button aria-pressed={all} onClick={() => setAll(true)}>
                All
              </button>
            </div>
          </div>
          {shown.length > 0 ? (
            <div className="scroll">
              <table>
                <thead>
                  <tr>
                    <th>Visit</th>
                    <th>Documents</th>
                    <th>Tests</th>
                    <th>Update</th>
                    <th>
                      <span className="sr">Next step</span>
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {shown.map((v) => (
                    <tr key={v.id}>
                      <td>
                        <button className="link" onClick={() => go({ page: "visits", id: v.id })}>
                          {v.person ?? (v.reason || "Visit")}
                        </button>
                        <br />
                        <small>{[day(v.date), v.specialty].filter(Boolean).join(", ")}</small>
                      </td>
                      <td>
                        {v.summary ? <Tag is="good">Summary filed</Tag> : <Tag is="plain">No summary yet</Tag>}
                        {v.stage === "documents" && (
                          <>
                            <br />
                            <button className="link" onClick={() => setNote(v)}>
                              Add your notes
                            </button>
                          </>
                        )}
                      </td>
                      <td className="tests">
                        {v.tests
                          .filter((t) => !t.dropped)
                          .map((t) => (
                            <div key={t.id}>
                              {t.what}
                              <br />
                              <TestState test={t} />
                            </div>
                          ))}
                      </td>
                      <td>
                        <Stage row={v} />
                      </td>
                      <td className="next">{u.recipient && <Next row={v} main={v === first} />}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <p className="quiet">Nothing is open.</p>
          )}
          <p className="quiet">
            “Marked sent by you” repeats what you told Salus. Salus cannot see whether a message was sent, delivered or read.
          </p>
        </section>
      )}
      {dialog === "preferences" && <Preferences onClose={() => setDialog(undefined)} />}
      {note && <AfterVisit visit={note} pcp={u.recipient} onClose={() => setNote(undefined)} />}
      {calendar && <CalendarReview {...calendar} people={people} onClose={() => setCalendar(undefined)} />}
    </div>
  );
}

/** What the person says about a visit, in their own words. */
export function AfterVisit({ visit, pcp, onClose }: { visit: Visit; pcp: Recipient | null; onClose(): void }) {
  const { changed } = useShell();
  const [v, setV] = useState({ ...say(visit, { state: visit.state || "happened" }) });
  const name = pcp?.name ?? "your primary care physician";
  return (
    <Dialog title={`After the visit of ${day(visit.date)}`} onClose={onClose}>
      <Form
        act="Save"
        onCancel={onClose}
        onSend={async () => {
          await call("after_visit", v);
          changed();
          onClose();
        }}
      >
        <div className="pair">
          <Choose
            label="Did it happen?"
            value={v.state}
            onChange={(state) => setV({ ...v, state })}
            options={[
              ["", "Not known yet"],
              ["happened", "Yes"],
              ["cancelled", "No"],
            ]}
          />
          <Choose
            label="Update for primary care"
            value={v.tell}
            onChange={(tell) => setV({ ...v, tell })}
            options={[
              ["", "As usual for this person"],
              ["yes", "Yes, for this visit"],
              ["no", "Not for this visit"],
            ]}
          />
        </div>
        <Input label="What was discussed" lines={2} value={v.discussed} onChange={(discussed) => setV({ ...v, discussed })} autoFocus />
        <Input label="What changed, such as medicines" lines={2} value={v.changes} onChange={(changes) => setV({ ...v, changes })} />
        <Input label="What comes next" lines={2} value={v.plan} onChange={(plan) => setV({ ...v, plan })} />
        <Input label={`For the attention of ${name}`} lines={2} value={v.for_pcp} onChange={(for_pcp) => setV({ ...v, for_pcp })} />
        <Input label="Tests ordered, one on each line" lines={2} value={v.tests} onChange={(tests) => setV({ ...v, tests })} />
        <p className="quiet">An update marks these words as your own note. Leave out what you do not know.</p>
      </Form>
    </Dialog>
  );
}

export function Choose<T extends string>(props: { label: string; value: T; options: [T, string][]; onChange(value: T): void }) {
  return (
    <div className="field">
      <label>
        {props.label}
        <select value={props.value} onChange={(e) => props.onChange(e.target.value as T)}>
          {props.options.map(([value, name]) => (
            <option key={value} value={value}>
              {name}
            </option>
          ))}
        </select>
      </label>
    </div>
  );
}

/** The part of a visit's page that is about the update. */
export function VisitUpdate({ row, pcp }: { row: VisitRow; pcp: Recipient | null }) {
  const { changed } = useShell();
  const documents = useData<Line[]>("documents") ?? [];
  const [editing, setEditing] = useState(false);
  const [, run] = useAction();
  const link = (test: Test, result: number | null, dropped = false) =>
    run(async () => (await call("change_expected", { id: test.id, result, dropped }), changed()));
  const results = documents.filter((d) => d.filed && ["lab", "imaging", "pathology", "procedure"].includes(d.kind) && d.date >= row.date);
  const said: [string, string][] = [
    ["Discussed", row.discussed],
    ["Changed", row.changes],
    ["Next", row.plan],
    ["For their attention", row.for_pcp],
  ];
  return (
    <div className="block">
      <h2>Update for {pcp?.name ?? "your primary care physician"}</h2>
      <div className="row">
        <div>
          <Stage row={row} />
        </div>
        <div className="actions">
          {row.stage === "confirm" ? <Happened visit={row} /> : pcp && <Next row={row} main />}
          <button onClick={() => setEditing(true)}>Your notes</button>
        </div>
      </div>
      {row.tests.map((t) => (
        <div className="row" key={t.id}>
          <div>
            <b>{t.what}</b>
            {t.dropped ? <Tag is="plain">Not waited for</Tag> : t.result ? <small>Result: {t.result.title}, {day(t.result.date)}</small> : <TestState test={t} />}
          </div>
          <div className="actions">
            {!t.dropped && (
              <select aria-label={`Result of ${t.what}`} value={t.result?.id ?? ""} onChange={(e) => link(t, Number(e.target.value) || null)}>
                <option value="">No result yet</option>
                {results.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.title}, {day(d.date)}
                  </option>
                ))}
              </select>
            )}
            {!t.result && <button onClick={() => link(t, null, !t.dropped)}>{t.dropped ? "Wait for it" : "Do not wait"}</button>}
          </div>
        </div>
      ))}
      {said.some(([, text]) => text) && (
        <dl className="facts said">
          {said.map(([name, text]) => text && [<dt key={name}>{name}</dt>, <dd key={`v${name}`}>{text}</dd>])}
        </dl>
      )}
      {editing && <AfterVisit visit={row} pcp={pcp} onClose={() => setEditing(false)} />}
    </div>
  );
}

function Preferences({ onClose }: { onClose(): void }) {
  const first = useData<Settings>("settings");
  return first ? <PreferencesForm first={first} onClose={onClose} /> : null;
}

const mine = ["update_style", "update_wait_days", "update_from", "update_limit", "clipboard_seconds", "your_name", "update_template"] as const;

function PreferencesForm({ first, onClose }: { first: Settings; onClose(): void }) {
  const { changed } = useShell();
  const [s, setS] = useState<Record<(typeof mine)[number], string>>(
    () => Object.fromEntries(mine.map((n) => [n, String(first[n])])) as Record<(typeof mine)[number], string>,
  );
  const archive = useData<Archive>("archive");
  const [, run] = useAction();
  const folder = archive?.places.find((p) => p.place === "attach");
  const set = (name: (typeof mine)[number]) => (value: string) => setS((now) => ({ ...now, [name]: value }));
  return (
    <Dialog title="Preferences for updates" onClose={onClose}>
      <Form
        act="Save"
        onCancel={onClose}
        onSend={async () => {
          for (const name of mine) {
            if (s[name] !== String(first[name])) await call("change_setting", { name, value: s[name] || (name === "update_limit" ? "0" : "") });
          }
          changed();
          onClose();
        }}
      >
        <div className="pair">
          <Choose label="Usual style" value={s.update_style} onChange={set("update_style")} options={styles.filter(([k]) => k !== "results")} />
          <Input label="Your name, to end the message" value={s.your_name} onChange={set("your_name")} />
          <Input label="Days to wait for a summary" type="number" value={s.update_wait_days} onChange={set("update_wait_days")} />
          <Input label="Propose visits since" type="date" value={s.update_from} onChange={set("update_from")} />
          <Input
            label="Characters the portal allows"
            type="number"
            value={s.update_limit}
            onChange={set("update_limit")}
            hint="0 if you do not know. Some practices allow 1,000."
          />
          <Choose
            label="Clear the clipboard after"
            value={s.clipboard_seconds}
            onChange={set("clipboard_seconds")}
            options={[...new Set(["60", "300", "900", s.clipboard_seconds])].map((n) => [n, many(Math.round(Number(n) / 60), "minute")])}
          />
        </div>
        <Input
          label="Your own template"
          lines={9}
          value={s.update_template}
          onChange={set("update_template")}
          hint="Lines whose names have nothing to say are left out. Between {each visit} and {end}: specialist, specialty, date, reason, findings, changes, tests, results, plan, for_pcp, missing. Anywhere: doctor, copied, earlier, pending, files, name."
        />
        <div className="row">
          <div>
            <b>Folder for files to attach</b>
            <small>{folder?.shown ?? "Not chosen yet. Salus asks when you first need it."}</small>
          </div>
          <button type="button" onClick={() => run(async () => (await call("pick_place", { place: "attach" }), changed()))}>
            {folder ? "Change" : "Choose"}
          </button>
        </div>
      </Form>
    </Dialog>
  );
}

/** Nothing from the calendar enters Salus before the person has seen it here. */
function CalendarReview(props: { entries: CalendarEntry[]; others: number; people: Person[]; onClose(): void }) {
  const { changed, tell } = useShell();
  const [rows, setRows] = useState(() =>
    props.entries.map((e) => {
      const at = e.utc ? new Date(e.utc) : undefined;
      const two = (n: number) => String(n).padStart(2, "0");
      const date = at ? localDay(at) : e.date;
      const time = at ? `${two(at.getHours())}:${two(at.getMinutes())}` : e.time;
      const same = e.visit_id !== null && !e.cancelled && e.visit_date === date && e.visit_time === time;
      // A cancelled appointment only matters when it is already here.
      const take = !same && (e.cancelled ? e.visit_id !== null : e.person_id !== null);
      return { ...e, date, time, same, take };
    }),
  );
  const chosen = rows.filter((r) => r.take);
  const change = (i: number, more: Partial<(typeof rows)[number]>) => setRows(rows.map((r, n) => (n === i ? { ...r, ...more } : r)));
  return (
    <Dialog title="Import from a calendar file" onClose={props.onClose} wide>
      <p>
        These entries look like medical appointments. {props.others > 0 && `${many(props.others, "other entry", "other entries")} stayed out. `}
        Tick what belongs in your archive.
      </p>
      <Form
        act={`Import ${many(chosen.length, "visit")}`}
        disabled={!chosen.length}
        onCancel={props.onClose}
        onSend={async () => {
          await call("import_visits", { visits: chosen });
          changed();
          tell(`${many(chosen.length, "visit")} imported.`);
          props.onClose();
        }}
      >
        <div className="scroll">
          <table>
            <thead>
              <tr>
                <th>
                  <span className="sr">Import</span>
                </th>
                <th>When</th>
                <th>Entry</th>
                <th>Person</th>
                <th>Remarks</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((r, i) => (
                <tr key={i}>
                  <td>
                    <input
                      type="checkbox"
                      aria-label={`Import ${r.title}, ${day(r.date)}`}
                      checked={r.take}
                      onChange={(e) => change(i, { take: e.target.checked })}
                    />
                  </td>
                  <td>
                    {day(r.date)}
                    <br />
                    <small>{r.time}</small>
                  </td>
                  <td>
                    {r.title || "No title"}
                    <br />
                    <small>{r.place}</small>
                  </td>
                  <td>
                    {r.visit_id === null ? (
                      <select
                        aria-label={`Person for ${r.title}, ${day(r.date)}`}
                        value={r.person_id ?? ""}
                        onChange={(e) => change(i, { person_id: Number(e.target.value) || null })}
                      >
                        <option value="">Not set</option>
                        {props.people.map((p) => (
                          <option key={p.id} value={p.id}>
                            {p.name}
                          </option>
                        ))}
                      </select>
                    ) : (
                      props.people.find((p) => p.id === r.person_id)?.name
                    )}
                  </td>
                  <td>
                    {r.cancelled && <Tag is="look">Cancelled</Tag>} {r.same && <Tag is="plain">Already here</Tag>}{" "}
                    {r.visit_id !== null && !r.same && !r.cancelled && (
                      <Tag is="look">{`Was ${day(r.visit_date)}${r.visit_time ? `, ${r.visit_time}` : ""}`}</Tag>
                    )}{" "}
                    {r.repeats && <Tag is="look">Repeats, first date only</Tag>}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </Form>
    </Dialog>
  );
}
