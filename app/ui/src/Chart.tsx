import { useLayoutEffect, useRef, useState, type PointerEvent } from "react";
import type { Happening, Metric } from "./api";
import { show, showMean, type About } from "./metrics";
import { day, monthName } from "./words";

const DAY = 86_400_000;
const at = (iso: string) => Date.parse(iso) / DAY;

function useWidth() {
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const watch = new ResizeObserver(([box]) => setWidth(Math.round(box!.contentRect.width)));
    watch.observe(ref.current!);
    return () => watch.disconnect();
  }, []);
  return [ref, width] as const;
}

/** Round numbers that span the values. */
function scale(low: number, high: number, wanted: number, whole: boolean): number[] {
  const span = high - low || Math.abs(high) || 1;
  const rough = span / wanted;
  const power = 10 ** Math.floor(Math.log10(rough));
  let step = [1, 2, 2.5, 5, 10].map((n) => n * power).find((n) => n >= rough)!;
  if (whole) step = Math.max(1, Math.round(step));
  const first = Math.floor(low / step);
  const last = Math.max(first + 1, Math.ceil(high / step));
  return Array.from({ length: last - first + 1 }, (_, i) => (first + i) * step);
}

/** The first days of months, not more than fit. */
function months(from: number, to: number, most: number): [number, string][] {
  const all: [number, string][] = [];
  const t = new Date(from * DAY);
  t.setUTCDate(1);
  for (;;) {
    t.setUTCMonth(t.getUTCMonth() + 1);
    const n = t.getTime() / DAY;
    if (n > to) break;
    const month = t.getUTCMonth();
    all.push([n, month === 0 ? String(t.getUTCFullYear()) : monthName(month)]);
  }
  const every = [1, 2, 3, 6, 12].find((n) => all.length / n <= most) ?? 24;
  return all.filter(([n]) => new Date(n * DAY).getUTCMonth() % Math.min(every, 12) === 0);
}

/** One measurement: a dot for each day, and a line for the mean of seven days. */
export function Chart(props: { about: About; metric: Metric; from: string; to: string; events?: Happening[]; large?: boolean }) {
  const { about, metric, large } = props;
  const [ref, width] = useWidth();
  const [near, setNear] = useState<number>();
  const height = large ? 280 : 104;
  const pad = { top: 8, right: 8, bottom: 20, left: large ? 58 : 48 };
  const events = props.events ?? [];

  const body = () => {
    const values = metric.values;
    if (!width || !values.length) return null;
    const numbers = values.map((v) => v[1]);
    const low = about.code === "steps" ? 0 : Math.min(...numbers);
    const ticks = scale(low, Math.max(...numbers), large ? 5 : 2, about.shape === "number" && about.digits === 0);
    const [bottom, top] = [ticks[0]!, ticks.at(-1)!];
    const [first, last] = [at(props.from), at(props.to)];
    const x = (n: number) => pad.left + ((n - first) / Math.max(1, last - first)) * (width - pad.left - pad.right);
    const y = (n: number) => height - pad.bottom - ((n - bottom) / (top - bottom)) * (height - pad.top - pad.bottom);
    const dots = values.map((v) => `M${x(at(v[0])).toFixed(1)} ${y(v[1]).toFixed(1)}h0`).join("");
    let before = -9;
    const line = metric.averages
      .map(([d, v]) => {
        const n = at(d);
        // A gap in the data stays a gap in the line.
        const move = n - before > 1 ? "M" : "L";
        before = n;
        return `${move}${x(n).toFixed(1)} ${y(v).toFixed(1)}`;
      })
      .join("");
    const dense = values.length / width;
    const move = (e: PointerEvent<SVGSVGElement>) => {
      const box = e.currentTarget.getBoundingClientRect();
      const n = first + ((e.clientX - box.left - pad.left) / (width - pad.left - pad.right)) * (last - first);
      let best = 0;
      values.forEach((v, i) => {
        if (Math.abs(at(v[0]) - n) < Math.abs(at(values[best]![0]) - n)) best = i;
      });
      setNear(best);
    };
    const chosen = near === undefined ? undefined : values[near];
    const mean = chosen && metric.averages.find(([d]) => d === chosen[0]);
    const happened = chosen && events.filter((e) => Math.abs(at(e.day) - at(chosen[0])) <= (last - first) / 120);
    return (
      <>
        <svg width={width} height={height} aria-hidden="true" onPointerMove={move} onPointerLeave={() => setNear(undefined)}>
          {ticks.map((t) => (
            <g key={t}>
              <line className="grid" x1={pad.left} x2={width - pad.right} y1={y(t)} y2={y(t)} />
              <text x={pad.left - 6} y={y(t) + 4} textAnchor="end">
                {show(about, t, false)}
              </text>
            </g>
          ))}
          {months(first, last, (width - pad.left) / (large ? 60 : 52)).map(([n, name]) => (
            <text key={n} x={x(n)} y={height - 4} textAnchor={x(n) > width - 24 ? "end" : "middle"}>
              {name}
            </text>
          ))}
          {events.map((e) => (
            <g key={`${e.source}${e.id}`} className="event">
              <line x1={x(at(e.day))} x2={x(at(e.day))} y1={pad.top} y2={height - pad.bottom} />
              <path d={`M${x(at(e.day))} ${pad.top - 5}l5 5-5 5-5-5z`} />
            </g>
          ))}
          <path className="dots" d={dots} strokeWidth={dense > 0.8 ? 2 : large ? 5 : 3} />
          <path className="mean" d={line} />
          {chosen && (
            <g className="near">
              <line x1={x(at(chosen[0]))} x2={x(at(chosen[0]))} y1={pad.top} y2={height - pad.bottom} />
              <circle cx={x(at(chosen[0]))} cy={y(chosen[1])} r="4.5" />
            </g>
          )}
        </svg>
        {chosen && (
          <div className="tip" style={{ left: Math.min(Math.max(x(at(chosen[0])), 80), width - 80) }}>
            <b>{show(about, chosen[1])}</b>
            <span>{day(chosen[0])}</span>
            {mean && <span>7-day mean {showMean(about, mean[1])}</span>}
            {happened!.map((e) => (
              <span key={`${e.source}${e.id}`}>
                {day(e.day)}: {e.text || "Visit"}
              </span>
            ))}
          </div>
        )}
      </>
    );
  };
  return (
    <div className="chart" ref={ref} style={{ height }}>
      {body() ?? <p className="quiet">No values in this time.</p>}
    </div>
  );
}
