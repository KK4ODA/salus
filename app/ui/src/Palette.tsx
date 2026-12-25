import { useEffect, useRef, useState } from "react";
import { call, type Found } from "./api";
import { Excerpt, useShell, type Where } from "./parts";
import { day } from "./words";

const pages: [string, Where][] = [
  ["Dashboard", { page: "dashboard" }],
  ["Inbox", { page: "inbox" }],
  ["Document library", { page: "library" }],
  ["Visits", { page: "visits" }],
  ["Care team", { page: "people" }],
  ["Care coordination", { page: "updates" }],
  ["Backup and archive", { page: "archive" }],
  ["Privacy and security", { page: "privacy" }],
];

/** Finds anything from anywhere. */
export function Palette({ onClose }: { onClose(): void }) {
  const { go, fail } = useShell();
  const [text, setText] = useState("");
  const [found, setFound] = useState<Found>();
  const box = useRef<HTMLDialogElement>(null);
  useEffect(() => box.current?.showModal(), []);
  useEffect(() => {
    if (!text.trim()) return setFound(undefined);
    let current = true;
    const timer = setTimeout(
      () => call<Found>("search", { text, limit: 8 }).then((f) => current && setFound(f), fail),
      80,
    );
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [text, fail]);
  const open = (to: Where) => {
    onClose();
    go(to);
  };
  const screens = pages.filter(([name]) => name.toLowerCase().includes(text.trim().toLowerCase()));
  const nothing = found && !screens.length && !found.documents.length && !found.people.length && !found.visits.length;
  return (
    <dialog ref={box} className="palette" onClose={onClose} aria-label="Search">
      <input
        type="search"
        placeholder="Words in a document, a name, a visit"
        aria-label="Search everything"
        value={text}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          const first = box.current?.querySelector<HTMLButtonElement>(".hits button");
          if (e.key === "Enter") first?.click();
          if (e.key === "ArrowDown") {
            e.preventDefault();
            first?.focus();
          }
        }}
      />
      <div
        className="hits"
        onKeyDown={(e) => {
          // Moves without opening, unlike in a list with a preview.
          if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
          e.preventDefault();
          const all = [...e.currentTarget.querySelectorAll("button")];
          const at = all.indexOf(document.activeElement as HTMLButtonElement) + (e.key === "ArrowDown" ? 1 : -1);
          if (at < 0) box.current?.querySelector("input")?.focus();
          else all[at]?.focus();
        }}
      >
        {found?.documents.map((d) => (
          <button key={`d${d.document}`} onClick={() => open({ page: "library", id: d.document, at: d.page ?? undefined, find: text })}>
            <b>{d.title}</b>
            <small>{[day(d.date), d.person, d.page && `page ${d.page}`].filter(Boolean).join(", ")}</small>
            <span>
              <Excerpt text={d.excerpt} />
            </span>
          </button>
        ))}
        {found?.people.map((p) => (
          <button key={`p${p.id}`} onClick={() => open({ page: "people", id: p.id })}>
            <b>{p.title}</b>
            <small>{p.detail || "Care team"}</small>
          </button>
        ))}
        {found?.visits.map((v) => (
          <button key={`v${v.id}`} onClick={() => open({ page: "visits", id: v.id })}>
            <b>{v.title}</b>
            <small>Visit, {v.detail}</small>
          </button>
        ))}
        {screens.map(([name, to]) => (
          <button key={name} onClick={() => open(to)}>
            <b>{name}</b>
            <small>Screen</small>
          </button>
        ))}
        {nothing && <p>Nothing matches. Scans and photos without text are found only by the details you entered.</p>}
      </div>
    </dialog>
  );
}
