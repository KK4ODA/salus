import { useState, type ReactNode } from "react";
import { call, type Connection, type Garmin as Status } from "../api";
import { about, kinds } from "../metrics";
import { Confirm, Dialog, Form, Heading, Input, Tag, useAction, useData, useShell } from "../parts";
import { day, explainCode, many, moment, today } from "../words";

const Row = ({ title, detail, tag, children }: { title: string; detail?: ReactNode; tag?: ReactNode; children?: ReactNode }) => (
  <div className="row">
    <div>
      <b>{title}</b>
      {detail && <small>{detail}</small>}
    </div>
    {tag}
    {children && <div className="actions">{children}</div>}
  </div>
);

/** Whether only a new key helps. */
export const needsKey = (c: Connection) =>
  !!c.connected_at && (c.trouble === "key_rejected" || c.trouble === "no_key" || (c.key_days !== null && c.key_days < 0));

export const keyEnds = (c: Connection) =>
  c.key_ends === null
    ? "You did not say when the key ends."
    : c.key_days! < 0
      ? `The key ended on ${day(c.key_ends)}.`
      : `The key ends on ${day(c.key_ends)}, in ${many(c.key_days!, "day")}.`;

export function Garmin() {
  const { changed, fail, garmin, tell } = useShell();
  const status = useData<Status>("garmin");
  const [dialog, setDialog] = useState<"connect" | "disconnect" | "remove">();
  const [busy, run] = useAction();
  if (!status) return null;
  const c = status.connection;
  const connected = !!c.connected_at;
  const set = (name: string, value: string) => call("change_setting", { name, value }).then(changed, fail);
  const close = () => setDialog(undefined);
  const state = needsKey(c) ? (
    <Tag is="bad">Needs a new key</Tag>
  ) : c.trouble ? (
    <Tag is="look">Stopped early</Tag>
  ) : c.ok_at ? (
    <Tag is="good">Working</Tag>
  ) : (
    <Tag is="plain">Nothing fetched yet</Tag>
  );
  return (
    <div className="page">
      <Heading title="Garmin" detail="Brings the measurements of your watch and scale to this PC. Salus only reads, and tells Garmin nothing about your health." />

      <section className="block">
        <h2>Your whole history, once</h2>
        <Row
          title="Account export"
          detail={
            status.imported_at
              ? `Last read ${moment(status.imported_at)}. Reading a newer export adds what is new.`
              : "Garmin prepares a ZIP file with everything in your account. Nothing goes online from here."
          }
        >
          <button className={connected ? undefined : "main"} disabled={busy} onClick={() => run(garmin.readExport)}>
            Choose the ZIP file
          </button>
        </Row>
        {!status.files && (
          <p className="quiet">
            Ask for it at garmin.com/account/datamanagement under “Export Your Data”. Garmin sends a link by mail, often within
            two days. Save the ZIP file on this PC and leave it as it is. It also holds places and recordings that Salus does not
            take, so keep it somewhere safe.
          </p>
        )}
      </section>

      <section className="block">
        <h2>New days, by themselves</h2>
        {!connected ? (
          <Row
            title="Connection with a key of your own"
            detail="You make the key in Garmin Connect. A separate small program of Salus uses it. The part with your records stays offline."
          >
            <button onClick={() => setDialog("connect")}>Connect</button>
          </Row>
        ) : (
          <>
            <Row
              title={c.ok_at ? `Last complete ${moment(c.ok_at)}` : "Connected"}
              detail={
                c.trouble
                  ? explainCode(c.trouble)
                  : c.ok_at
                    ? "Everything that Garmin gives was fetched."
                    : "The first time takes a few minutes. You can go on working."
              }
              tag={state}
            >
              <button className="main" disabled={busy || needsKey(c)} onClick={() => run(garmin.fetchNow)}>
                Fetch now
              </button>
            </Row>
            <Row title="Key" detail={keyEnds(c)} tag={c.key_soon && !needsKey(c) && <Tag is="look">Ends soon</Tag>}>
              <button onClick={() => setDialog("connect")}>Enter a new key</button>
              <button className="danger" onClick={() => setDialog("disconnect")}>
                Disconnect
              </button>
            </Row>
            <Row title="How often" detail="Only while Salus is open and unlocked.">
              <select aria-label="How often" value={c.hours} onChange={(e) => set("garmin_hours", e.target.value)}>
                {[3, 6, 12, 24].map((h) => (
                  <option key={h} value={h}>
                    Every {h} hours
                  </option>
                ))}
                <option value={0}>Only when I ask</option>
              </select>
            </Row>
            <Row title="From" detail="An earlier day fetches more. What is here already stays.">
              <input
                type="date"
                aria-label="From"
                min="2000-01-01"
                max={today()}
                defaultValue={c.from ?? ""}
                onBlur={(e) => e.target.value && e.target.value !== c.from && set("garmin_from", e.target.value)}
              />
            </Row>
            <Row title="Look again at" detail="Garmin corrects recent days when a watch reports late.">
              <select aria-label="Look again at" value={c.recheck_days} onChange={(e) => set("garmin_recheck_days", e.target.value)}>
                {[7, 14, 30].map((d) => (
                  <option key={d} value={d}>
                    The last {d} days
                  </option>
                ))}
              </select>
              <button
                disabled={busy}
                onClick={() => run(async () => (await call("garmin_again"), await garmin.fetchNow()))}
              >
                All days again
              </button>
            </Row>
            {c.refused.length > 0 && (
              <p className="quiet">Garmin does not give Salus these with your key: {c.refused.map((k) => kinds[k]).join(", ")}.</p>
            )}
          </>
        )}
      </section>

      {(status.coverage.length > 0 || status.sessions > 0) && (
        <section className="block">
          <h2>What is here</h2>
          <p className="quiet">
            {many(status.sessions, "exercise session")}. A day without a value stays empty: the watch was off, or your model does
            not measure it.
          </p>
          <div className="scroll">
            <table>
              <thead>
                <tr>
                  <th>Measurement</th>
                  <th>First day</th>
                  <th>Last day</th>
                  <th>Days with a value</th>
                  <th>Longest gap</th>
                </tr>
              </thead>
              <tbody>
                {status.coverage.map((m) => (
                  <tr key={m.metric}>
                    <td>{about(m.metric).name}</td>
                    <td>{day(m.first)}</td>
                    <td>{day(m.last)}</td>
                    <td>
                      {m.days.toLocaleString("en-US")} of {m.span.toLocaleString("en-US")}
                    </td>
                    <td>{m.gap ? `${many(m.gap.days, "day")} from ${day(m.gap.from)}` : "None"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <Row title="Remove all Garmin measurements" detail="From this archive. Your Garmin account, your marks and older backups keep theirs.">
            <button className="danger" onClick={() => setDialog("remove")}>
              Remove
            </button>
          </Row>
        </section>
      )}

      <section className="block">
        <h2>What Salus leaves out</h2>
        <p>
          Places and routes, names of sessions, your name and account numbers are taken out before anything is stored. Heart
          rate by the minute, the course of a single night, and recordings of sessions are not read in this version.
        </p>
      </section>

      {dialog === "connect" && <Connect again={connected} onClose={close} />}
      {dialog === "disconnect" && (
        <Confirm
          title="Disconnect from Garmin?"
          act="Disconnect"
          onClose={close}
          onYes={() => run(async () => (await call("garmin_disconnect"), tell("Key removed from this PC."), changed()))}
        >
          <p>
            Salus removes the key from Windows. Your measurements stay. To end the key itself, delete it in Garmin Connect where
            you made it.
          </p>
        </Confirm>
      )}
      {dialog === "remove" && (
        <Confirm
          title="Remove all Garmin measurements?"
          act="Remove"
          onClose={close}
          onYes={() => run(async () => (await call("garmin_remove"), tell("Garmin measurements removed."), changed()))}
        >
          <p>
            You can read the export again, or fetch the days again.
            {connected && " Salus stays connected and fetches again by itself. Disconnect first if you do not want that."}
          </p>
        </Confirm>
      )}
    </div>
  );
}

function Connect({ again, onClose }: { again: boolean; onClose(): void }) {
  const { changed, garmin } = useShell();
  const [key, setKey] = useState("");
  const [ends, setEnds] = useState("");
  return (
    <Dialog title={again ? "Enter a new Garmin key" : "Connect to Garmin"} onClose={onClose}>
      <ol className="plain">
        <li>In your browser, sign in at connect.garmin.com and open connect.garmin.com/app/settings/personalApiToken.</li>
        <li>Make a key. You choose how long it lasts, one year at most.</li>
        <li>Copy it here. Garmin shows it only once.</li>
      </ol>
      <Form
        act="Connect"
        disabled={!key.trim()}
        onCancel={onClose}
        onSend={async () => {
          await call("garmin_connect", { key, ends, today: today() });
          setKey("");
          changed();
          onClose();
          void garmin.fetchNow();
        }}
      >
        <Input
          label="Key"
          type="password"
          value={key}
          onChange={setKey}
          hint="Whoever has it can read your Garmin account. Windows keeps it in its Credential Manager, not in the archive or a backup."
          autoFocus
        />
        <Input label="Last day of the key" type="date" value={ends} onChange={setEnds} hint="Salus reminds you two weeks before. You can leave it empty." />
      </Form>
    </Dialog>
  );
}
