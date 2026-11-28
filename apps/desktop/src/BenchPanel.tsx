// Bench measurements and lessons (M9.8, schema v12 ADR-0077; comparison ADR-0076): what a person
// measured on a built board, compared with EAK's predicted DC drop, and what they learned from it.
// Read through the `bench_report` IPC; recorded only through the engine commands
// RecordBenchMeasurement and RecordLesson, which the engine accepts from a person only (an agent's
// call is refused). With nothing recorded the comparison is BLOCKED; a measurement EAK cannot
// predict is UNKNOWN with the missing input named; nothing here is measured, derived or invented.
import { useEffect, useState } from "react";
import { api } from "./api";
import { PERSON_KEY } from "./RequirementsPanel";
import type { Agreement, BenchView, Command, LessonKind } from "./types";

export const AGREEMENT_TEXT: Record<Agreement, string> = {
  AGREES: "agrees within the measurement's uncertainty",
  DISAGREES: "disagrees: outside the measurement's uncertainty",
  UNKNOWN: "UNKNOWN: no prediction",
  REFUSED: "REFUSED: not compared",
};
const KINDS: LessonKind[] = ["rework", "failure", "observation"];
const volts = (v: number) => `${(v * 1000).toFixed(3)} mV`;

interface Props {
  revision: number;
  busy: boolean;
  /** Runs one engine command; resolves true when accepted. */
  onCommand: (c: Command) => Promise<boolean>;
  load?: () => Promise<BenchView>;
}

const EMPTY = { board: "", rev: "", sha: "", net: "", to: "", current: "", measured: "", uncertainty: "", instrument: "", at: "" };
type Draft = typeof EMPTY;

/** A finite number from a form field, or null (empty or not a number). */
const num = (s: string): number | null => (s.trim() === "" || !Number.isFinite(Number(s)) ? null : Number(s));

export function BenchPanel({ revision, busy, onCommand, load = api.benchReport }: Props) {
  const [view, setView] = useState<BenchView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [person, setPerson] = useState(() => localStorage.getItem(PERSON_KEY) ?? "");
  const [m, setM] = useState<Draft>(EMPTY);
  const [lesson, setLesson] = useState({ kind: "rework" as LessonKind, text: "", board: "", findings: "" });

  useEffect(() => {
    let live = true;
    load()
      .then((r) => live && (setView(r), setError(null)))
      .catch((e) => live && setError(String(e)));
    return () => {
      live = false;
    };
  }, [revision, load]);

  if (error)
    return (
      <section className="bench" aria-label="Bench measurements">
        <p role="alert" className="error">
          Bench records could not be read: {error}
        </p>
      </section>
    );
  if (!view)
    return (
      <section className="bench" aria-label="Bench measurements">
        <p className="muted">Reading bench records…</p>
      </section>
    );

  const who = person.trim();
  const name = (v: string) => {
    setPerson(v);
    localStorage.setItem(PERSON_KEY, v);
  };
  const field = (k: keyof Draft, label: string, placeholder = "") => (
    <label>
      {label}{" "}
      <input aria-label={label} value={m[k]} placeholder={placeholder} onChange={(e) => setM({ ...m, [k]: e.target.value })} />
    </label>
  );
  const rev = num(m.rev);
  const current = num(m.current);
  const measured = num(m.measured);
  const uncertainty = num(m.uncertainty);
  const missing = [
    !who && "your name",
    !m.board.trim() && "board serial",
    (rev === null || rev < 0 || !Number.isInteger(rev)) && "built-from revision",
    !m.sha.trim() && "built-from EAK-IR hash",
    !m.net.trim() && "net",
    !m.to.trim() && "sink pad",
    (current === null || current <= 0) && "a positive current",
    measured === null && "measured drop",
    (uncertainty === null || uncertainty < 0) && "a non-negative uncertainty",
  ].filter((x): x is string => typeof x === "string");
  const recordMeasurement = async () => {
    if (missing.length || rev === null || current === null || measured === null || uncertainty === null) return;
    const ok = await onCommand({
      type: "RecordBenchMeasurement",
      measurement: {
        board_serial: m.board.trim(),
        revision: rev,
        input_sha256: m.sha.trim(),
        net: m.net.trim(),
        to: m.to.trim(),
        current_a: current,
        measured_v: measured,
        uncertainty_v: uncertainty,
        instrument: m.instrument.trim(),
        operator: who,
        measured_at: m.at.trim(),
      },
    });
    if (ok) setM(EMPTY);
  };
  const lessonMissing = !who || !lesson.text.trim();
  const recordLesson = async () => {
    if (lessonMissing) return;
    const ok = await onCommand({
      type: "RecordLesson",
      kind: lesson.kind,
      text: lesson.text.trim(),
      board_serial: lesson.board.trim() || null,
      finding_ids: lesson.findings
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean),
      author: who,
    });
    if (ok) setLesson({ ...lesson, text: "", findings: "" });
  };

  return (
    <section className="bench" aria-label="Bench measurements" data-status={view.status}>
      <h3 className="side-h">Bench · revision {view.revision}</h3>
      <p className="bench-status" aria-label="Comparison status">
        <span className="badge">{view.status}</span>{" "}
        {view.status === "BLOCKED" ? "no measurement of a board of this design is recorded: nothing is compared" : `${view.comparisons.length} measurement(s) compared with the predicted DC drop`}
      </p>
      <p className="muted" role="note" data-human-only="1">
        Only a person records measurements and lessons: the engine refuses them from an agent. EAK measures nothing; every value below is the person's record.
      </p>
      <label>
        Your name{" "}
        <input aria-label="Your name" value={person} onChange={(e) => name(e.target.value)} />
      </label>

      {view.comparisons.length > 0 && (
        <ol className="bench-list" aria-label="Measurements against prediction">
          {view.comparisons.map((c, i) => {
            // Recorded measurements come first, in the order of the log.
            const rec = c.recorded ? view.measurements[i]?.measurement : undefined;
            return (
              <li key={i} data-agreement={c.agreement}>
                <strong>
                  {c.board_serial} · {c.net} → {c.to}
                </strong>
                <span>
                  measured {volts(c.measured_v)} ± {volts(c.uncertainty_v)}
                  {c.predicted_v !== null ? `, predicted ${volts(c.predicted_v)}` : ""}
                  {c.difference_v !== null ? `, difference ${volts(c.difference_v)}` : ""}
                </span>
                <span className="badge">{AGREEMENT_TEXT[c.agreement]}</span>
                <span className="muted">{c.reason}</span>
                {rec && (
                  <span className="muted">
                    {rec.operator}
                    {rec.instrument ? `, ${rec.instrument}` : ""}
                    {rec.measured_at ? `, ${rec.measured_at}` : ""}
                  </span>
                )}
              </li>
            );
          })}
        </ol>
      )}
      {view.unmeasured.length > 0 && <p className="muted">Predicted but not measured: {view.unmeasured.join(", ")}.</p>}

      <details className="bench-form" aria-label="Record a measurement">
        <summary>Record a measurement</summary>
        <div className="req-edit">
          {field("board", "Board serial")}
          {field("rev", "Built from revision")}
          {field("sha", "Built from EAK-IR hash", "input_sha256 of the output package")}
          <button type="button" onClick={() => setM({ ...m, rev: String(view.revision), sha: view.input_sha256 })} title="Only when the board was built from this revision: its output package carries this revision and hash">
            Built from this revision (r{view.revision})
          </button>
          {field("net", "Net")}
          {field("to", "Sink pad", "REFDES.PAD")}
          {field("current", "Current (A)")}
          {field("measured", "Measured drop (V)")}
          {field("uncertainty", "Uncertainty (V)")}
          {field("instrument", "Instrument")}
          {field("at", "Measured at", "date and time")}
          <button type="button" className="primary" disabled={busy || missing.length > 0} title={missing.length ? `Needs ${missing.join(", ")}` : "RecordBenchMeasurement, as you"} onClick={recordMeasurement}>
            Record measurement
          </button>
          {missing.length > 0 && <p className="muted">Needs {missing.join(", ")}.</p>}
        </div>
      </details>

      <h4>Lessons</h4>
      {view.lessons.length === 0 ? (
        <p className="muted">No lesson recorded.</p>
      ) : (
        <ol className="bench-list" aria-label="Lessons">
          {view.lessons.map((l) => (
            <li key={l.id} data-kind={l.kind}>
              <strong>{l.kind}</strong> {l.text}
              <span className="muted">
                {l.author}, revision {l.recorded_revision}
                {l.board_serial ? `, board ${l.board_serial}` : ""}
                {l.finding_ids?.length ? `, findings ${l.finding_ids.join(", ")}` : ""}
              </span>
            </li>
          ))}
        </ol>
      )}
      <details className="bench-form" aria-label="Record a lesson">
        <summary>Record a lesson</summary>
        <div className="req-edit">
          <label>
            Kind{" "}
            <select aria-label="Lesson kind" value={lesson.kind} onChange={(e) => setLesson({ ...lesson, kind: e.target.value as LessonKind })}>
              {KINDS.map((k) => (
                <option key={k} value={k}>
                  {k}
                </option>
              ))}
            </select>
          </label>
          <label>
            What happened{" "}
            <textarea aria-label="Lesson text" value={lesson.text} onChange={(e) => setLesson({ ...lesson, text: e.target.value })} />
          </label>
          <label>
            Board serial (optional){" "}
            <input aria-label="Lesson board serial" value={lesson.board} onChange={(e) => setLesson({ ...lesson, board: e.target.value })} />
          </label>
          <label>
            Finding ids{" "}
            <input aria-label="Finding ids" placeholder="comma separated" value={lesson.findings} onChange={(e) => setLesson({ ...lesson, findings: e.target.value })} />
          </label>
          <button type="button" className="primary" disabled={busy || lessonMissing} title={lessonMissing ? "Needs your name and the text" : "RecordLesson, as you"} onClick={recordLesson}>
            Record lesson
          </button>
        </div>
      </details>
      <details>
        <summary>Source and limitations</summary>
        <p className="muted">{view.source}</p>
        <ul>
          {view.limitations.map((l) => (
            <li key={l}>{l}</li>
          ))}
        </ul>
      </details>
    </section>
  );
}
