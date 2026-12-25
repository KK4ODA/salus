import { useCallback, useEffect, useRef, useState } from "react";
import { call, type Archive, type Line, type Settings, type Style, type Update, type Updates } from "../api";
import { Confirm, Dialog, Form, Heading, Input, Tag, useAction, useData, useShell } from "../parts";
import { day, kindName, many, moment, parts, size, styles, today, updateEvents } from "../words";

const STEPS = ["Review", "Approve", "Send in the portal", "Record"];

/** Folders that a program copies to its servers. */
const CLOUD = /dropbox|onedrive|google ?drive|my drive|icloud/i;

export function UpdatePage({ id }: { id: number }) {
  const { go, change, changed, fail, tell } = useShell();
  const [u, setU] = useState<Update>();
  const [text, setText] = useState({ subject: "", body: "" });
  const [checking, setChecking] = useState(false);
  const [dialog, setDialog] = useState<"sent" | "reply" | "discard" | "not_sent">();
  const [again, setAgain] = useState<object>();
  const [busy, run] = useAction();
  const settings = useData<Settings>("settings");
  const dirty = useRef(false);
  const latest = useRef(text);
  latest.current = text;

  const show = useCallback((next: Update) => {
    setU(next);
    // Words that are being typed are newer than what was saved.
    if (!dirty.current) setText({ subject: next.subject, body: next.body });
  }, []);
  useEffect(() => {
    let current = true;
    call<Update>("update", { id }).then((next) => current && show(next), fail);
    return () => {
      current = false;
    };
  }, [id, change, fail, show]);
  const save = useCallback(async () => {
    if (!dirty.current) return;
    dirty.current = false;
    setU(await call<Update>("update_text", { id, ...latest.current }));
  }, [id]);
  useEffect(() => {
    if (!dirty.current) return;
    const timer = setTimeout(() => save().catch(fail), 500);
    return () => clearTimeout(timer);
  }, [text, save, fail]);
  useEffect(() => () => void save().catch(() => {}), [save]);

  if (!u || !settings) return null;
  const draft = u.state === "draft";
  const step = draft ? (checking ? 1 : 0) : u.state === "sent" ? 3 : 2;
  const act = (name: string, args: object = {}) =>
    run(async () => {
      show(await call<Update>(name, { id, ...args }));
      changed();
    });
  const type = (more: Partial<typeof text>) => {
    dirty.current = true;
    setText({ ...text, ...more });
  };
  /** Writes the text anew, which would lose what the person typed. */
  const rewrite = async (more: object, sure = false) => {
    await save().catch(fail);
    if (!sure && (u.edited || latest.current.body !== u.body)) return setAgain(more);
    await act("update_change", more);
  };
  const title = u.visits.map((v) => [v.specialty || v.person || "Visit", day(v.date)].join(", ")).join("; ");
  const attached = u.files.filter((f) => f.attached);
  const count = text.body.length;
  const over = settings.update_limit > 0 && count > settings.update_limit;

  return (
    <div className="page">
      <Heading title={`Update for ${u.recipient.name}`} detail={title}>
        {(draft || u.state === "approved") && (
          <button className="danger" onClick={() => setDialog("discard")}>
            Discard
          </button>
        )}
        <button onClick={() => go({ page: "updates" })}>Care coordination</button>
      </Heading>
      <ol className="progress">
        {STEPS.map((name, i) => (
          <li key={name} aria-current={i === step ? "step" : undefined} className={i < step ? "past" : undefined}>
            {name}
          </li>
        ))}
      </ol>
      <div className="columns letter">
        <div>
          {step === 0 ? (
            <>
              {u.stale && (
                <div className="notice">
                  <p>
                    <Tag is="look">Records or contact details have changed since this draft was made.</Tag>
                  </p>
                  <button disabled={busy} onClick={() => rewrite({ refresh: true })}>
                    Take in the changes
                  </button>
                </div>
              )}
              <div className="field">
                <label>
                  Style
                  <select value={u.style} disabled={busy} onChange={(e) => rewrite({ style: e.target.value as Style })}>
                    {styles.map(([key, name]) => (
                      <option key={key} value={key}>
                        {name}
                      </option>
                    ))}
                  </select>
                </label>
              </div>
              <Input label="Subject" value={text.subject} onChange={(subject) => type({ subject })} />
              <Input
                label="Message"
                lines={20}
                value={text.body}
                onChange={(body) => type({ body })}
                hint={
                  over ? (
                    <Tag is="look">{`${count.toLocaleString("en-US")} characters, more than the ${settings.update_limit.toLocaleString("en-US")} you set for the portal`}</Tag>
                  ) : (
                    `${count.toLocaleString("en-US")} characters`
                  )
                }
              />
              <div className="actions">
                <button
                  className="main"
                  disabled={busy || !text.body.trim() || !text.subject.trim()}
                  onClick={() => run(async () => (await save(), setChecking(true)))}
                >
                  Check before approval
                </button>
              </div>
            </>
          ) : (
            <>
              {step === 2 && <Send u={u} act={act} busy={busy} onSent={() => setDialog("sent")} />}
              {step === 3 && (
                <div className="notice">
                  <p>
                    <Tag is="plain">Marked sent by you, {day(u.sent_on)}</Tag>
                  </p>
                  <p>
                    Salus keeps the exact text and does not propose the same information again. It cannot see whether the
                    message was delivered or read.
                  </p>
                  {u.reply_on ? (
                    <p>
                      Reply noted {day(u.reply_on)}
                      {u.reply_note && `: ${u.reply_note}`}{" "}
                      {u.reply_id && (
                        <button className="link" onClick={() => go({ page: "library", id: u.reply_id! })}>
                          Open the reply
                        </button>
                      )}
                    </p>
                  ) : (
                    u.reply_wanted && <p>You expect a reply.</p>
                  )}
                  <div className="actions">
                    <button className="main" onClick={() => go({ page: "updates" })}>
                      Done
                    </button>
                    <button onClick={() => setDialog("reply")}>{u.reply_on ? "Change the reply" : "Note a reply"}</button>
                    <button onClick={() => setDialog("not_sent")}>I did not send it</button>
                  </div>
                </div>
              )}
              {step === 3 && u.copies.length > 0 && <Copies u={u} act={act} busy={busy} />}
              <h2>{text.subject}</h2>
              <div className="paper-text sheet">{text.body}</div>
              {step === 1 && (
                <>
                  <p className="quiet">
                    You approve exactly this text, this recipient and {attached.length ? many(attached.length, "file") : "no files"}. Any
                    change needs a new approval. Nothing is sent by Salus.
                  </p>
                  <div className="actions">
                    <button
                      className="main"
                      disabled={busy || !u.recipient_confirmed || u.stale}
                      onClick={() => act("update_approve", text)}
                    >
                      Approve message and files
                    </button>
                    <button onClick={() => setChecking(false)}>Edit again</button>
                  </div>
                </>
              )}
            </>
          )}
        </div>
        <aside>
          <section className="block">
            <h2>Recipient</h2>
            <dl className="facts">
              <dt>Name</dt>
              <dd>{u.recipient.name}</dd>
              <dt>Practice</dt>
              <dd>{u.recipient.practice || "Not set"}</dd>
              <dt>Portal</dt>
              <dd>{u.recipient.portal || "Not set"}</dd>
            </dl>
            {draft &&
              (u.recipient_confirmed ? (
                <Tag is="good">Confirmed by you</Tag>
              ) : (
                <>
                  <p>
                    <Tag is="look">Not confirmed yet</Tag>
                  </p>
                  <button
                    disabled={busy || u.stale}
                    onClick={() =>
                      run(async () => {
                        await call("update_recipient", { print: u.recipient_print });
                        changed();
                      })
                    }
                  >
                    This recipient is right
                  </button>
                </>
              ))}
          </section>
          <section className="block">
            <h2>Files to attach</h2>
            {(step === 0 ? u.files : attached).map((f) => (
              <label className="tick" key={f.position}>
                {step === 0 && (
                  <input
                    type="checkbox"
                    checked={f.attached}
                    disabled={busy}
                    onChange={async (e) => {
                      const file = [f.position, e.target.checked];
                      await save().catch(fail);
                      const keep_text = u.edited || latest.current.body !== u.body;
                      await act("update_change", { file, keep_text });
                      if (keep_text) tell("Your text stays as it is. Check what it says about attached files.");
                    }}
                  />
                )}
                <span>
                  {f.title}
                  <br />
                  <small>{f.size === null ? "No longer in the archive" : size(f.size)}</small>
                </span>
              </label>
            ))}
            {!(step === 0 ? u.files : attached).length && <p className="quiet">None.</p>}
          </section>
          {draft && u.said.length > 0 && (
            <section className="block">
              <h2>What the documents say about copies</h2>
              {u.said.map((s, i) => (
                <p key={i}>
                  “{s.text}”
                  <br />
                  <Source document={s.document_id} page={s.page} title={s.title} />
                </p>
              ))}
            </section>
          )}
          {step === 0 && <Joined u={u} busy={busy} onVisits={(visits) => rewrite({ visits })} />}
          <section className="block">
            <h2>{step === 0 ? "What to tell, and where it comes from" : "Where the statements come from"}</h2>
            {u.lines
              .filter((l) => step === 0 || (l.used && l.fits))
              .map((l) => (
                <div className="tick" key={l.position}>
                  {step === 0 && (
                    <input
                      type="checkbox"
                      aria-label={`${parts[l.part]}: ${l.text}`}
                      checked={l.used && l.fits}
                      disabled={busy || !l.fits}
                      onChange={(e) => rewrite({ line: [l.position, e.target.checked] })}
                    />
                  )}
                  <div className="statement">
                    <small>
                      {parts[l.part]}
                      {!l.fits && ", not in this style"}
                    </small>
                    <span>{l.text}</span>
                    {l.origin === "document" && l.document_id ? (
                      <Source document={l.document_id} page={l.page} title={l.title ?? "Document"} />
                    ) : (
                      <small>{{ you: "Your own words", salus: "Added by Salus", document: "Document no longer here" }[l.origin]}</small>
                    )}
                  </div>
                </div>
              ))}
            {step === 0 && !u.lines.some((l) => l.used && l.fits) && (
              <p className="quiet">There is nothing to tell yet. Add your notes on the visit’s page, or file its summary.</p>
            )}
          </section>
          {step > 1 && (
            <section className="block">
              <h2>History</h2>
              <dl className="facts">
                {u.events.map(([at, what], i) => [<dt key={i}>{moment(at)}</dt>, <dd key={`v${i}`}>{updateEvents[what] ?? what}</dd>])}
              </dl>
            </section>
          )}
        </aside>
      </div>
      <p className="quiet">
        For anything urgent, call the practice or your local emergency number. Portal messages can stay unread for days.
      </p>
      {again && (
        <Confirm
          title="Replace your changes?"
          act="Write it anew"
          onClose={() => setAgain(undefined)}
          onYes={() => rewrite(again, true)}
        >
          <p>You changed the text by hand. Salus writes it anew for this, and your changes are lost.</p>
        </Confirm>
      )}
      {dialog === "discard" && (
        <Confirm
          title="Discard this update?"
          act="Discard"
          onClose={() => setDialog(undefined)}
          onYes={() =>
            run(async () => {
              dirty.current = false;
              await call("update_discard", { id });
              changed();
              go({ page: "updates" });
            })
          }
        >
          <p>The text is removed. The visit, its documents and your notes stay, and you can prepare an update again.</p>
        </Confirm>
      )}
      {dialog === "not_sent" && (
        <Confirm title="You did not send it?" act="Mark as not sent" onClose={() => setDialog(undefined)} onYes={() => act("update_not_sent")}>
          <p>The update goes back to “approved, not sent”, with the same text.</p>
        </Confirm>
      )}
      {dialog === "sent" && (
        <Sent
          onClose={() => setDialog(undefined)}
          onSend={async (on, reply_wanted) => {
            show(await call<Update>("update_sent", { id, on, today: today(), reply_wanted }));
            changed();
          }}
        />
      )}
      {dialog === "reply" && (
        <Reply
          u={u}
          onClose={() => setDialog(undefined)}
          onSend={async (reply) => {
            show(await call<Update>("update_reply", { id, ...reply }));
            changed();
          }}
        />
      )}
    </div>
  );
}

function Source({ document, page, title }: { document: number; page: number | null; title: string }) {
  const { go } = useShell();
  return (
    <small>
      <button className="link" onClick={() => go({ page: "library", id: document, at: page ?? undefined })}>
        {title}
        {page && `, page ${page}`}
      </button>
    </small>
  );
}

/** Several visits in one message, when they belong together. */
function Joined({ u, busy, onVisits }: { u: Update; busy: boolean; onVisits(ids: number[]): void }) {
  const all = useData<Updates>("updates", { today: today() });
  const ids = u.visits.map((v) => v.id);
  const more = all?.visits.filter((v) => ["ready", "documents", "news"].includes(v.stage) && !ids.includes(v.id)) ?? [];
  if (ids.length < 2 && !more.length) return null;
  return (
    <section className="block">
      <h2>Visits in this update</h2>
      {u.visits.map((v) => (
        <div className="row" key={v.id}>
          <div>
            <b>{v.person ?? "Visit"}</b>
            <small>{day(v.date)}</small>
          </div>
          {ids.length > 1 && (
            <button disabled={busy} onClick={() => onVisits(ids.filter((i) => i !== v.id))}>
              Take out
            </button>
          )}
        </div>
      ))}
      {more.length > 0 && (
        <div className="field">
          <select aria-label="Add another visit" value="" disabled={busy} onChange={(e) => onVisits([...ids, Number(e.target.value)])}>
            <option value="">Add another visit…</option>
            {more.map((v) => (
              <option key={v.id} value={v.id}>
                {v.person ?? "Visit"}, {day(v.date)}
              </option>
            ))}
          </select>
        </div>
      )}
    </section>
  );
}

type Act = (name: string, args?: object) => Promise<void>;

function Copies({ u, act, busy }: { u: Update; act: Act; busy: boolean }) {
  const { fail } = useShell();
  return (
    <div className="row">
      <div>
        <b>{many(u.copies.length, "copy", "copies")} outside the archive</b>
        <small>They are not encrypted. Remove them when the message is sent.</small>
      </div>
      <div className="actions">
        <button onClick={() => call("update_show_files", { id: u.id }).catch(fail)}>Open the folder</button>
        <button disabled={busy} onClick={() => act("update_remove_files")}>
          Remove the copies
        </button>
      </div>
    </div>
  );
}

/** Salus copies, the person sends. */
function Send({ u, act, busy, onSent }: { u: Update; act: Act; busy: boolean; onSent(): void }) {
  const { changed, tell, fail } = useShell();
  const settings = useData<Settings>("settings");
  const archive = useData<Archive>("archive");
  const [saving, run] = useAction();
  const handed = u.state === "handed";
  const files = u.files.filter((f) => f.attached);
  const folder = archive?.places.find((p) => p.place === "attach");
  const site = u.recipient.portal.match(/https:\/\/[^\s,;?#()<>"']+/)?.[0];
  const minutes = many(Math.round((settings?.clipboard_seconds ?? 300) / 60), "minute");
  const saveFiles = (pictures: boolean) =>
    run(async () => {
      if (!folder) await call("pick_place", { place: "attach" });
      const { left } = await call<{ left: string[] }>("update_files", { id: u.id, pictures });
      changed();
      if (left.length) tell(`Salus cannot make pictures of: ${left.join(", ")}. Save the originals for these.`);
    });
  return (
    <section className="block">
      <h2>Send it yourself</h2>
      <ol className="steps">
        <li className="row">
          <div>
            <b>Copy the message</b>
            <small>Salus clears it from the clipboard after {minutes}. Windows is asked to keep it out of its clipboard history.</small>
          </div>
          {handed && <Tag is="plain">Copied</Tag>}
          <div className="actions">
            <button disabled={busy} onClick={() => act("update_copy", { subject: true }).then(() => tell("Subject copied."))}>
              Copy subject
            </button>
            <button className={handed ? undefined : "main"} disabled={busy} onClick={() => act("update_copy")}>
              {handed ? "Copy again" : "Copy message"}
            </button>
          </div>
        </li>
        {files.length > 0 && (
          <li className="row">
            <div>
              <b>Put {many(files.length, "file")} into a folder, to attach</b>
              <small>
                {folder ? `${folder.shown}. ` : "You choose the folder. "}
                The copies are not encrypted. Some portals take only pictures.
              </small>
              {folder && CLOUD.test(folder.shown) && <Tag is="look">This folder may be copied to a cloud service</Tag>}
            </div>
            <div className="actions">
              <button disabled={saving} onClick={() => saveFiles(false)}>
                {saving ? "Working…" : "Save originals"}
              </button>
              <button disabled={saving} onClick={() => saveFiles(true)}>
                Save as pictures
              </button>
            </div>
          </li>
        )}
        <li className="row">
          <div>
            <b>Open the portal</b>
            <small>{site ? `${site}, in your browser. Sign in there yourself.` : "Open it as you usually do. With its web address in the care team, Salus can open it."}</small>
          </div>
          {site && (
            <div className="actions">
              <button onClick={() => call("open_portal", { id: u.recipient.id }).catch(fail)}>Open portal</button>
            </div>
          )}
        </li>
        <li className="row">
          <div>
            <b>Paste, attach, check the recipient, and send</b>
            <small>Then tell Salus, which cannot see it.</small>
          </div>
          <div className="actions">
            {handed ? (
              <button disabled={busy} onClick={() => act("update_not_sent")}>
                I did not send it
              </button>
            ) : (
              <button disabled={busy} onClick={() => act("update_edit")}>
                Edit again
              </button>
            )}
            <button className={handed ? "main" : undefined} disabled={busy} onClick={onSent}>
              I sent it
            </button>
          </div>
        </li>
      </ol>
      {u.copies.length > 0 && <Copies u={u} act={act} busy={busy} />}
    </section>
  );
}

function Sent({ onClose, onSend }: { onClose(): void; onSend(on: string, reply: boolean): Promise<void> }) {
  const [on, setOn] = useState(today());
  const [reply, setReply] = useState(false);
  return (
    <Dialog title="You sent it" onClose={onClose}>
      <Form act="Mark as sent" disabled={!on} onCancel={onClose} onSend={async () => (await onSend(on, reply), onClose())}>
        <Input label="Date" type="date" max={today()} value={on} onChange={setOn} required />
        <label className="tick">
          <input type="checkbox" checked={reply} onChange={(e) => setReply(e.target.checked)} />I expect a reply
        </label>
      </Form>
    </Dialog>
  );
}

function Reply(props: { u: Update; onClose(): void; onSend(reply: object): Promise<void> }) {
  const { u } = props;
  const documents = useData<Line[]>("documents") ?? [];
  const [on, setOn] = useState(u.reply_on ?? today());
  const [document, setDocument] = useState(u.reply_id);
  const [note, setNote] = useState(u.reply_note);
  const since = documents.filter((d) => ["message", "note", "other", ""].includes(d.kind) && d.date >= (u.sent_on ?? ""));
  return (
    <Dialog title="Note a reply" onClose={props.onClose}>
      <Form
        act="Save"
        disabled={!on}
        onCancel={props.onClose}
        onSend={async () => (await props.onSend({ on, document, note }), props.onClose())}
      >
        <Input label="Date of the reply" type="date" value={on} onChange={setOn} required />
        <div className="field">
          <label>
            Document with the reply
            <select value={document ?? ""} onChange={(e) => setDocument(Number(e.target.value) || null)}>
              <option value="">None</option>
              {since.map((d) => (
                <option key={d.id} value={d.id}>
                  {[d.title, kindName(d.kind), day(d.date)].filter(Boolean).join(", ")}
                </option>
              ))}
            </select>
          </label>
        </div>
        <Input label="Your note" lines={3} value={note} onChange={setNote} />
      </Form>
    </Dialog>
  );
}
