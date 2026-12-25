import { useState, type ReactNode } from "react";
import { call, type Archive, type Backup, type Place } from "../api";
import { Confirm, Dialog, Form, Heading, Input, Tag, useAction, useData, useShell } from "../parts";
import { many, moment, size } from "../words";

export function Backups() {
  const { changed, tell } = useShell();
  const a = useData<Archive>("archive");
  const [busy, run] = useAction();
  const [doing, setDoing] = useState("");
  const [dialog, setDialog] = useState<"password" | "export">();
  if (!a) return null;
  const of = (place: Place) => a.places.find((p) => p.place === place);
  const pick = (place: Place) => run(async () => (await call("pick_place", { place }), changed()));
  const forget = (place: Place) => run(async () => (await call("forget_place", { place }), changed()));
  const work = (what: string, job: () => Promise<string>) =>
    run(async () => {
      setDoing(what);
      try {
        tell(await job());
      } finally {
        setDoing("");
        changed();
      }
    });
  const backUp = (place: "backup" | "drive") =>
    work(place, async () => {
      const made = await call<Backup>("backup", { place });
      return `Backup made, reopened and checked: ${many(made.documents, "document")}.`;
    });
  const where = (place: Place, empty: string): ReactNode => {
    const p = of(place);
    return p ? p.shown : empty;
  };
  const last = (b: Backup | null) => (b ? `. Last backup ${moment(b.at)}, ${size(b.size)}` : ". No backup there yet");
  const state = (place: Place, b?: Backup | null) => {
    const p = of(place);
    if (!p) return null;
    if (!p.present) return <Tag is="look">Not connected</Tag>;
    return b ? <Tag is="good">Tested</Tag> : null;
  };
  const choose = (place: Place) => (
    <button disabled={busy} onClick={() => pick(place)}>
      {of(place) ? "Change" : "Choose"}
    </button>
  );
  const vaultReady = of("vault") && of("vault_program") && a.vault.password_set;
  return (
    <div className="page">
      <Heading
        title="Backup and archive"
        detail={`${many(a.documents, "document")}, ${size(a.size)} on this PC`}
      />
      <section className="block">
        <h2>Backups</h2>
        <p>
          A backup is one encrypted file with everything in it. Salus opens each new one again and checks every document
          before it counts. Your password or recovery key opens it on any PC with Salus.
        </p>
        <div className="row">
          <div>
            <b>Every day</b>
            <small>
              {where("backup", "Choose a folder. One inside Dropbox also survives the loss of this PC.")}
              {of("backup") && last(a.backup)}
            </small>
          </div>
          {state("backup", a.backup)}
          <div className="actions">
            {choose("backup")}
            {of("backup") && (
              <button className="main" disabled={busy} onClick={() => backUp("backup")}>
                {doing === "backup" ? "Checking…" : "Back up now"}
              </button>
            )}
          </div>
        </div>
        <div className="row">
          <div>
            <b>External drive</b>
            <small>
              {where("drive", "Choose a folder on a drive that you keep apart from this PC. Salus reminds you each week.")}
              {of("drive") && last(a.drive)}
            </small>
          </div>
          {state("drive", a.drive)}
          <div className="actions">
            {choose("drive")}
            {of("drive") && (
              <button disabled={busy || !of("drive")!.present} onClick={() => backUp("drive")}>
                {doing === "drive" ? "Checking…" : "Back up now"}
              </button>
            )}
          </div>
        </div>
        <p className="quiet">
          Salus keeps one backup for each of the last 7 days, 8 weeks and 12 months. To restore one, lock Salus and choose
          “Restore a backup”.
        </p>
      </section>

      <section className="block">
        <h2>Readable copies in a Cryptomator vault</h2>
        <p>
          Filed documents are copied into your vault in Dropbox under clear names, by year. You can open them on another
          device with Cryptomator, without Salus. The vault is open only while Salus copies.
        </p>
        <ol className="steps">
          <li className="row">
            <div>
              <b>Cryptomator command line</b>
              <small>
                {where("vault_program", "Install the Cryptomator command line and WinFsp, then choose cryptomator-cli.exe.")}
              </small>
            </div>
            {state("vault_program")}
            <div className="actions">{choose("vault_program")}</div>
          </li>
          <li className="row">
            <div>
              <b>Vault</b>
              <small>{where("vault", "Create a vault in Cryptomator, then choose its folder here.")}</small>
            </div>
            {state("vault")}
            <div className="actions">{choose("vault")}</div>
          </li>
          <li className="row">
            <div>
              <b>Vault password</b>
              <small>{a.vault.password_set ? "Kept inside your encrypted archive." : "Salus needs it to open the vault."}</small>
            </div>
            <div className="actions">
              <button disabled={busy} onClick={() => setDialog("password")}>
                {a.vault.password_set ? "Change" : "Enter"}
              </button>
            </div>
          </li>
        </ol>
        {vaultReady && (
          <div className="row">
            <div>
              <b>{many(a.vault.copied, "document")} in the vault</b>
              <small>
                {a.vault.filled_at ? `Updated ${moment(a.vault.filled_at)}` : "Not updated yet"}
                {a.vault.waiting > 0 && `. ${a.vault.waiting} waiting`}
              </small>
            </div>
            <div className="actions">
              <button
                disabled={busy}
                onClick={() =>
                  work("vault", async () => {
                    const { copied } = await call<{ copied: number }>("fill_vault");
                    return copied ? `${many(copied, "document")} copied. The vault is locked again.` : "The vault was up to date.";
                  })
                }
              >
                {doing === "vault" ? "Copying…" : "Update now"}
              </button>
            </div>
          </div>
        )}
      </section>

      <section className="block">
        <h2>Bringing in and taking out</h2>
        <div className="row">
          <div>
            <b>Import folder</b>
            <small>
              {where("import", "Choose a folder, and Salus imports new files from it by itself. It never changes or deletes them.")}
            </small>
          </div>
          {state("import")}
          <div className="actions">
            {of("import") && (
              <button disabled={busy} onClick={() => forget("import")}>
                Stop
              </button>
            )}
            {choose("import")}
          </div>
        </div>
        <div className="row">
          <div>
            <b>Export everything</b>
            <small>Every original with its details, as ordinary files that any program can open.</small>
          </div>
          <div className="actions">
            <button disabled={busy || !a.documents} onClick={() => setDialog("export")}>
              {doing === "export" ? "Exporting…" : "Export"}
            </button>
          </div>
        </div>
      </section>

      {dialog === "password" && <VaultPassword set={a.vault.password_set} onClose={() => setDialog(undefined)} />}
      {dialog === "export" && (
        <Confirm
          title="Export without encryption?"
          act="Choose a place"
          onClose={() => setDialog(undefined)}
          onYes={() =>
            work("export", async () => {
              await call("export");
              return "Everything exported. The exported files are not encrypted.";
            })
          }
        >
          <p>Anyone who can open the exported file can read your records. Keep it somewhere safe, or delete it after use.</p>
        </Confirm>
      )}
    </div>
  );
}

function VaultPassword({ set, onClose }: { set: boolean; onClose(): void }) {
  const { changed } = useShell();
  const [password, setPassword] = useState("");
  const save = async (value: string) => {
    await call("set_vault_password", { password: value });
    changed();
    onClose();
  };
  return (
    <Dialog title="Vault password" onClose={onClose}>
      <Form act="Save" disabled={!password} onCancel={onClose} onSend={() => save(password)}>
        <Input
          label="Password of the Cryptomator vault"
          type="password"
          value={password}
          onChange={setPassword}
          hint="Salus gives it to Cryptomator on this PC and to no one else."
          autoFocus
        />
      </Form>
      {set && (
        <p className="other">
          <button className="link" onClick={() => save("")}>
            Forget the saved password
          </button>
        </p>
      )}
    </Dialog>
  );
}
