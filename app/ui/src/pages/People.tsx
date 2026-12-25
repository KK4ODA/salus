import { useEffect, useState } from "react";
import { call, type Candidate, type Details, type Line, type Person, type Updates, type Visit } from "../api";
import {
  arrows,
  Confirm,
  Dialog,
  Empty,
  Form,
  Heading,
  Input,
  Tag,
  useAction,
  useData,
  useShell,
} from "../parts";
import { DocumentRow } from "./Visits";
import { day, many, today } from "../words";

const none: Details = {
  name: "",
  specialty: "",
  organization: "",
  address: "",
  phone: "",
  fax: "",
  email: "",
  website: "",
  portal: "",
  note: "",
  is_pcp: false,
  no_updates: false,
};
const labels: [Exclude<keyof Details, "is_pcp" | "no_updates">, string][] = [
  ["name", "Name"],
  ["specialty", "Specialty"],
  ["organization", "Practice or hospital"],
  ["phone", "Phone"],
  ["fax", "Fax"],
  ["email", "Email"],
  ["website", "Website"],
  ["portal", "Patient portal"],
  ["address", "Address"],
  ["note", "Your note"],
];

export function PersonDialog(props: { first?: Person; onClose(): void; onSaved?(id: number): void }) {
  const { changed } = useShell();
  const [d, setD] = useState<Details & { id?: number }>(() => {
    if (!props.first) return none;
    const { id, ...all } = props.first;
    return { id, ...(Object.fromEntries(Object.keys(none).map((k) => [k, all[k as keyof Details]])) as unknown as Details) };
  });
  return (
    <Dialog title={d.id ? "Edit details" : "Add someone"} onClose={props.onClose}>
      <Form
        act="Save"
        disabled={!d.name.trim()}
        onCancel={props.onClose}
        onSend={async () => {
          const id = await call<number>("save_person", d);
          changed();
          props.onSaved?.(id);
          props.onClose();
        }}
      >
        <Input label="Name" value={d.name} onChange={(name) => setD({ ...d, name })} autoFocus required />
        <label className="tick">
          <input type="checkbox" checked={d.is_pcp} onChange={(e) => setD({ ...d, is_pcp: e.target.checked })} />
          My primary care physician
        </label>
        {!d.is_pcp && (
          <label className="tick">
            <input type="checkbox" checked={d.no_updates} onChange={(e) => setD({ ...d, no_updates: e.target.checked })} />
            Visits here are routine and need no update for my primary care physician
          </label>
        )}
        <div className="pair">
          {labels.slice(1, 8).map(([field, label]) => (
            <Input key={field} label={label} value={d[field]} onChange={(v) => setD({ ...d, [field]: v })} />
          ))}
        </div>
        <Input label="Address" lines={2} value={d.address} onChange={(address) => setD({ ...d, address })} />
        <Input label="Your note" lines={3} value={d.note} onChange={(note) => setD({ ...d, note })} />
      </Form>
    </Dialog>
  );
}

/** Nothing from the note enters Salus before the person has seen it here. */
function Review({ found, people, onClose }: { found: Candidate[]; people: Person[]; onClose(): void }) {
  const { changed, tell } = useShell();
  const [off, setOff] = useState<Set<number>>(new Set(found.flatMap((c, i) => (c.unsure ? [i] : []))));
  const chosen = found.filter((_, i) => !off.has(i));
  return (
    <Dialog title="Import from your note" onClose={onClose} wide>
      <p>
        Salus read {many(found.length, "person", "people")} from the note, which stays as it is. For someone already on
        your care team, only empty details are filled in.
      </p>
      <Form
        act={`Import ${many(chosen.length, "person", "people")}`}
        disabled={!chosen.length}
        onCancel={onClose}
        onSend={async () => {
          await call("import_people", { people: chosen });
          changed();
          tell(`${many(chosen.length, "person", "people")} imported.`);
          onClose();
        }}
      >
        <div className="scroll">
          <table>
            <thead>
              <tr>
                <th>
                  <span className="sr">Import</span>
                </th>
                <th>Name</th>
                <th>Specialty and practice</th>
                <th>Contact</th>
                <th>Remarks</th>
              </tr>
            </thead>
            <tbody>
              {found.map((c, i) => (
                <tr key={i}>
                  <td>
                    <input
                      type="checkbox"
                      aria-label={`Import ${c.name}`}
                      checked={!off.has(i)}
                      onChange={() => {
                        const next = new Set(off);
                        if (!next.delete(i)) next.add(i);
                        setOff(next);
                      }}
                    />
                  </td>
                  <td>
                    {c.name}
                    <br />
                    <small>Line {c.line}</small>
                  </td>
                  <td>
                    {c.specialty}
                    <br />
                    <small>{c.organization}</small>
                  </td>
                  <td>
                    {c.phone}
                    <br />
                    <small>{c.email}</small>
                  </td>
                  <td>
                    {c.is_pcp && <Tag is="good">Primary care</Tag>}{" "}
                    {c.existing !== null && (
                      <Tag is="plain">Same as {people.find((p) => p.id === c.existing)?.name ?? "someone here"}</Tag>
                    )}{" "}
                    {c.unsure && <Tag is="look">May not be a person</Tag>}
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

export function People({ id }: { id?: number }) {
  const { changed, fail, tell, go } = useShell();
  const people = useData<Person[]>("people");
  const documents = useData<Line[]>("documents") ?? [];
  const visits = useData<Visit[]>("visits") ?? [];
  const updates = useData<Updates>("updates", { today: today() });
  const [chosen, setChosen] = useState(id);
  const [dialog, setDialog] = useState<"add" | "edit" | "remove">();
  const [found, setFound] = useState<Candidate[]>();
  const [busy, run] = useAction();
  useEffect(() => {
    if (people && !people.some((p) => p.id === chosen)) setChosen(people[0]?.id);
  }, [people, chosen]);
  if (!people) return null;
  const person = people.find((p) => p.id === chosen);
  const pick = () =>
    call<Candidate[]>("pick_note").then(
      (all) => (all.length ? setFound(all) : tell("Salus found no people in this note.")),
      fail,
    );
  const own = documents.filter((d) => d.person_id === chosen);
  const sent = updates?.history.filter((m) => m.recipient_id === chosen && m.state === "sent") ?? [];
  const seen = visits.filter((v) => v.person_id === chosen);
  return (
    <>
      <Heading title="Care team" detail={people.length > 0 && many(people.length, "person", "people")}>
        {people.length > 0 && (
          <>
            <button onClick={pick}>Import from Obsidian</button>
            <button onClick={() => setDialog("add")}>Add someone</button>
          </>
        )}
      </Heading>
      {!people.length ? (
        <Empty title="No one here yet">
          <p>
            Do you keep your physicians in an Obsidian note? Choose that one note, and Salus shows what it read before
            anything is added.
          </p>
          <div className="actions">
            <button className="main" onClick={pick}>
              Choose the note
            </button>
            <button onClick={() => setDialog("add")}>Add someone by hand</button>
          </div>
        </Empty>
      ) : (
        <div className="browse two">
          <div className="side">
            <div className="list" onKeyDown={arrows}>
              {people.map((p) => (
                <button key={p.id} aria-pressed={p.id === chosen} onClick={() => setChosen(p.id)}>
                  <b>{p.name}</b>
                  <small>{[p.specialty, p.organization].filter(Boolean).join(", ") || "No details yet"}</small>
                  {p.is_pcp && <Tag is="good">Primary care physician</Tag>}
                </button>
              ))}
            </div>
          </div>
          {person && (
            <section className="whole" aria-label={person.name}>
              <div className="heading">
                <div>
                  <h1>{person.name}</h1>
                  <p className="quiet">
                    {person.is_pcp ? <Tag is="good">Primary care physician</Tag> : person.specialty}
                  </p>
                </div>
                <div className="actions">
                  {!person.is_pcp && (
                    <button
                      disabled={busy}
                      onClick={() =>
                        run(async () => {
                          await call("save_person", { ...person, is_pcp: true });
                          changed();
                        })
                      }
                    >
                      Set as primary care
                    </button>
                  )}
                  <button onClick={() => setDialog("edit")}>Edit</button>
                  <button className="danger" onClick={() => setDialog("remove")}>
                    Remove
                  </button>
                </div>
              </div>
              <dl className="facts">
                {labels.slice(1).map(
                  ([field, label]) =>
                    person[field] && [<dt key={field}>{label}</dt>, <dd key={`v${field}`}>{person[field]}</dd>],
                )}
                {person.no_updates && !person.is_pcp && [<dt key="u">Updates</dt>, <dd key="v">Routine visits, no update needed</dd>]}
                <dt>Added</dt>
                <dd>{person.source === "obsidian" ? "From your Obsidian note" : "By you"}</dd>
              </dl>
              {(person.is_pcp || sent.length > 0) && (
                <div className="block">
                  <h2>Updates marked sent by you</h2>
                  {sent.map((m) => (
                    <button className="row" key={m.id} onClick={() => go({ page: "updates", id: m.id })}>
                      <span className="when">{day(m.sent_on)}</span>
                      <div>
                        <b>{m.subject}</b>
                        {m.reply_on && <small>Reply noted {day(m.reply_on)}</small>}
                      </div>
                    </button>
                  ))}
                  {!sent.length && <p className="quiet">None yet.</p>}
                </div>
              )}
              <div className="block">
                <h2>Visits</h2>
                {seen.map((v) => (
                  <button className="row" key={v.id} onClick={() => go({ page: "visits", id: v.id })}>
                    <span className="when">{day(v.date)}</span>
                    <div>
                      <b>{v.reason || "Visit"}</b>
                      <small>{v.documents ? many(v.documents, "document") : "No documents"}</small>
                    </div>
                  </button>
                ))}
                {!seen.length && <p className="quiet">No visits recorded.</p>}
              </div>
              <div className="block">
                <h2>Documents</h2>
                {own.map((d) => (
                  <DocumentRow key={d.id} line={d} />
                ))}
                {!own.length && <p className="quiet">No documents name this person.</p>}
              </div>
            </section>
          )}
        </div>
      )}
      {(dialog === "add" || dialog === "edit") && (
        <PersonDialog
          first={dialog === "edit" ? person : undefined}
          onClose={() => setDialog(undefined)}
          onSaved={setChosen}
        />
      )}
      {dialog === "remove" && person && (
        <Confirm
          title={`Remove ${person.name}?`}
          act="Remove"
          onClose={() => setDialog(undefined)}
          onYes={() => run(async () => (await call("remove_person", { id: person.id }), changed()))}
        >
          <p>Their contact details are removed. Documents and visits stay, without a person.</p>
        </Confirm>
      )}
      {found && <Review found={found} people={people} onClose={() => setFound(undefined)} />}
    </>
  );
}
