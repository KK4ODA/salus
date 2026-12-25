import { useMemo, useState } from "react";
import { call, type Comparison, type Happening, type Metric, type Session, type Trends as All } from "../api";
import { Chart } from "../Chart";
import { about, difference, groups, hows, show, showMean } from "../metrics";
import { Dialog, Empty, Form, Heading, Input, Tag, useAction, useData, useShell } from "../parts";
import { day, many, today } from "../words";

const ranges: [number, string][] = [
  [91, "3 months"],
  [182, "6 months"],
  [365, "1 year"],
  [730, "2 years"],
  [1826, "5 years"],
];

export function Trends() {
  const { go } = useShell();
  const [view, setView] = useState<"time" | "compare">("time");
  const [length, setLength] = useState(182);
  const [marking, setMarking] = useState(false);
  const [from, to] = [today(length), today()];
  const all = useData<All>("trends", { from, to });
  if (!all) return null;
  if (!all.metrics.length && !all.sessions.length && view === "time" && length < 1826)
    return (
      <div className="page">
        <Heading title="Health trends" />
        <Empty title="No measurements here yet">
          <p>Read the export of your Garmin account, or connect Salus with a key of your own. If your measurements are older, choose a longer time.</p>
          <div className="actions">
            <button className="main" onClick={() => go({ page: "garmin" })}>
              Set up Garmin
            </button>
            <button onClick={() => setLength(1826)}>Show 5 years</button>
          </div>
        </Empty>
      </div>
    );
  return (
    <div className="page full">
      <Heading title="Health trends" detail="What your watch and scale reported. Nothing here is a diagnosis or an alarm.">
        <button onClick={() => setMarking(true)}>Mark a day</button>
      </Heading>
      <div className="bar">
        <div className="choice" role="group" aria-label="View">
          <button aria-pressed={view === "time"} onClick={() => setView("time")}>
            Over time
          </button>
          <button aria-pressed={view === "compare"} onClick={() => setView("compare")}>
            Before and after
          </button>
        </div>
        {view === "time" && (
          <div className="choice" role="group" aria-label="Length">
            {ranges.map(([days, name]) => (
              <button key={days} aria-pressed={length === days} onClick={() => setLength(days)}>
                {name}
              </button>
            ))}
          </div>
        )}
      </div>
      {view === "time" ? <OverTime all={all} from={from} to={to} /> : <BeforeAfter />}
      {marking && <MarkDialog onClose={() => setMarking(false)} />}
    </div>
  );
}

function OverTime({ all, from, to }: { all: All; from: string; to: string }) {
  const [open, setOpen] = useState<string>();
  const by = new Map(all.metrics.map((m) => [m.metric, m]));
  const chosen = open && by.get(open);
  return (
    <>
      <p className="key">
        <i className="dot" /> one day <i className="stroke" /> mean of 7 days, when at least 4 have a value
      </p>
      {groups.map(([group, list]) => {
        const present = list.filter((a) => by.has(a.code));
        return (
          present.length > 0 && (
            <section className="block" key={group}>
              <h2>{group}</h2>
              <div className="cards">
                {present.map((a) => {
                  const m = by.get(a.code)!;
                  return (
                    <button className="card" key={a.code} onClick={() => setOpen(a.code)}>
                      <b>{a.name}</b>
                      <span className="now">{m.week.value !== null ? showMean(a, m.week.value) : "No recent value"}</span>
                      <small>
                        {m.week.value !== null ? `Mean of ${many(m.week.days, "day")} in the last 7` : `Last on ${day(m.latest.day)}`}
                      </small>
                      <Chart about={a} metric={m} from={from} to={to} />
                    </button>
                  );
                })}
              </div>
            </section>
          )
        );
      })}
      {all.sessions.length > 0 && <Exercise sessions={all.sessions} />}
      {chosen && <Large metric={chosen} events={all.events} from={from} to={to} onClose={() => setOpen(undefined)} />}
    </>
  );
}

function Large({ metric, events, from, to, onClose }: { metric: Metric; events: Happening[]; from: string; to: string; onClose(): void }) {
  const a = about(metric.metric);
  const [table, setTable] = useState(false);
  const means = useMemo(() => new Map(metric.averages), [metric]);
  const { usual, week } = metric;
  return (
    <Dialog title={a.name} onClose={onClose} wide>
      <p className="quiet">
        {hows[a.how]}. {a.what}
      </p>
      {table ? (
        <div className="scroll tall" tabIndex={0} role="region" aria-label={`${a.name}, day by day`}>
          <table>
            <thead>
              <tr>
                <th>Day</th>
                <th>Value</th>
                <th>7-day mean</th>
                <th>From</th>
                <th>Before a correction</th>
              </tr>
            </thead>
            <tbody>
              {[...metric.values].reverse().map(([d, value, connection, before]) => (
                <tr key={d}>
                  <td>{day(d)}</td>
                  <td>{show(a, value)}</td>
                  <td>{means.has(d) ? showMean(a, means.get(d)!) : ""}</td>
                  <td>{connection ? "Garmin connection" : "Garmin export"}</td>
                  <td>{before !== null && show(a, before)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <Chart about={a} metric={metric} from={from} to={to} events={events} large />
      )}
      <dl className="facts">
        <dt>Last 7 days</dt>
        <dd>{week.value !== null ? `${showMean(a, week.value)}, from ${many(week.days, "day")}` : "No values"}</dd>
        <dt>Usual for you</dt>
        <dd>
          {usual
            ? `${show(a, usual.low, false)} to ${show(a, usual.high)} on half of the days. Middle ${show(a, usual.middle)}, from ${usual.days} days in the 12 weeks before.`
            : "Not enough days yet. Salus needs 28 in the 12 weeks before."}
        </dd>
        <dt>Latest</dt>
        <dd>
          {show(a, metric.latest.value)} on {day(metric.latest.day)}
        </dd>
        {events.length > 0 && !table && (
          <>
            <dt>Diamonds</dt>
            <dd>Visits, procedures and days you marked. Point near one to read it.</dd>
          </>
        )}
      </dl>
      <div className="actions end">
        <button onClick={() => setTable(!table)}>{table ? "Show chart" : "Show table"}</button>
        <button onClick={onClose}>Close</button>
      </div>
    </Dialog>
  );
}

const sport = (what: string) => {
  const words = what.replaceAll("_", " ");
  return words.charAt(0).toUpperCase() + words.slice(1);
};

function Exercise({ sessions }: { sessions: Session[] }) {
  const [whole, setWhole] = useState(false);
  const [time, way] = [about("sleep"), about("distance")];
  return (
    <section className="block">
      <h2>Exercise</h2>
      <div className="scroll">
        <table>
          <thead>
            <tr>
              <th>Day</th>
              <th>What</th>
              <th>Time</th>
              <th>Distance</th>
              <th>Heart rate, mean and highest</th>
            </tr>
          </thead>
          <tbody>
            {sessions.slice(0, whole ? undefined : 8).map((s, i) => (
              <tr key={i}>
                <td>
                  {day(s.day)}, {s.time}
                </td>
                <td>{sport(s.what)}</td>
                <td>{s.seconds && show(time, s.seconds / 3600)}</td>
                <td>{s.metres && show(way, s.metres / 1000)}</td>
                <td>{s.heart_avg && [s.heart_avg, s.heart_max].filter(Boolean).map((n) => Math.round(n!)).join(" and ")}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {sessions.length > 8 && (
        <button onClick={() => setWhole(!whole)}>{whole ? "Show fewer" : `Show all ${sessions.length}`}</button>
      )}
    </section>
  );
}

const from = { visit: "Visit", document: "Document", mark: "Your mark" };
const key = (e: Happening) => `${e.source}${e.id}`;

function BeforeAfter() {
  const { changed } = useShell();
  const events = useData<Happening[]>("events", { from: today(365 * 10), to: today() });
  const [chosen, setChosen] = useState("");
  const [span, setSpan] = useState(30);
  const [, run] = useAction();
  const event = events?.find((e) => key(e) === chosen) ?? events?.[0];
  if (!events) return null;
  if (!event)
    return (
      <Empty title="Nothing to compare around yet">
        <p>Salus offers your visits, filed reports of procedures and hospital stays, and days that you mark yourself.</p>
      </Empty>
    );
  return (
    <>
      <div className="bar">
        <div className="field">
          <label htmlFor="event">Around</label>
          <select id="event" value={key(event)} onChange={(e) => setChosen(e.target.value)}>
            {events.map((e) => (
              <option key={key(e)} value={key(e)}>
                {day(e.day)}: {e.text || "Visit"} ({from[e.source].toLowerCase()})
              </option>
            ))}
          </select>
        </div>
        <div className="choice" role="group" aria-label="Days before and after">
          {[14, 30, 60].map((n) => (
            <button key={n} aria-pressed={span === n} onClick={() => setSpan(n)}>
              {n} days
            </button>
          ))}
        </div>
        {event.source === "mark" && (
          <button className="danger" onClick={() => run(async () => (await call("remove_mark", { id: event.id }), changed()))}>
            Remove this mark
          </button>
        )}
      </div>
      <Compared event={event} span={span} />
    </>
  );
}

function Compared({ event, span }: { event: Happening; span: number }) {
  const c = useData<Comparison>("compare", { day: event.day, span, today: today() });
  if (!c) return null;
  const by = new Map(c.metrics.map((m) => [m.metric, m]));
  const others = c.events.filter((e) => key(e) !== key(event));
  return (
    <>
      <div className="notice">
        <p>
          A difference does not show that the event caused it. Seasons, illness, travel, a new watch and chance change these
          numbers too. The day itself is in neither column.
          {c.after_days < span && ` Only ${many(c.after_days, "day")} of ${span} after it have passed.`}
        </p>
      </div>
      {!c.metrics.length ? (
        <p className="quiet">There are no measurements around this day.</p>
      ) : (
        <div className="scroll">
          <table className="compare">
            <thead>
              <tr>
                <th>Measurement</th>
                <th>Mean before</th>
                <th>Mean after</th>
                <th>Difference</th>
              </tr>
            </thead>
            {groups.map(([group, list]) => {
              const rows = list.filter((a) => by.has(a.code));
              return (
                rows.length > 0 && (
                  <tbody key={group}>
                    <tr>
                      <th colSpan={4} scope="rowgroup">
                        {group}
                      </th>
                    </tr>
                    {rows.map((a) => {
                      const { before, after, enough } = by.get(a.code)!;
                      const cell = (m: typeof before) => (
                        <td>
                          {m.value === null ? "None" : showMean(a, m.value)}
                          <small>{many(m.days, "day")}</small>
                        </td>
                      );
                      return (
                        <tr key={a.code}>
                          <td>{a.name}</td>
                          {cell(before)}
                          {cell(after)}
                          <td>{enough ? difference(a, after.value! - before.value!) : <Tag is="plain">Too few days</Tag>}</td>
                        </tr>
                      );
                    })}
                  </tbody>
                )
              );
            })}
          </table>
        </div>
      )}
      {others.length > 0 && (
        <section className="block">
          <h2>Also in these days</h2>
          {others.map((e) => (
            <div className="row" key={key(e)}>
              <span className="when">{day(e.day)}</span>
              <div>
                <b>{e.text || "Visit"}</b>
                <small>{from[e.source]}</small>
              </div>
            </div>
          ))}
        </section>
      )}
    </>
  );
}

function MarkDialog({ onClose }: { onClose(): void }) {
  const { changed, tell } = useShell();
  const [on, setOn] = useState(today());
  const [text, setText] = useState("");
  return (
    <Dialog title="Mark a day" onClose={onClose}>
      <p>For something that could matter later, such as a new medicine, a new watch or a long journey.</p>
      <Form
        act="Save"
        disabled={!on || !text.trim()}
        onCancel={onClose}
        onSend={async () => {
          await call("save_mark", { day: on, text });
          tell("Day marked.");
          changed();
          onClose();
        }}
      >
        <Input label="Day" type="date" max={today()} value={on} onChange={setOn} required />
        <Input label="What" value={text} onChange={setText} autoFocus />
      </Form>
    </Dialog>
  );
}
