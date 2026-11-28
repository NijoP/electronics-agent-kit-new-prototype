// Sourcing report (roadmap M5.9) of the open revision, through the `library_query` IPC: the
// harness's own `library_sourcing_report`, so the app shows exactly what the agents see. The
// person states the build quantity and the oldest offer age to trust; nothing is assumed. Stock
// and price are each source's statement at its retrieval time: nothing is reserved or ordered,
// and a line is never shown as available without a fresh covering offer.
import { useState } from "react";
import { api } from "../api";

export type LibraryTool =
  | "library_find_candidates"
  | "library_compare_candidates"
  | "library_check_equivalence"
  | "library_sourcing_report";

export interface PartKey {
  manufacturer: string;
  mpn: string;
}

export type InventoryState = "covered" | "short" | "out_of_stock" | "stock_not_stated" | "stale_only" | "no_offer" | "not_found";
export type Procurement = "ready" | "at_risk" | "blocked";
export type Freshness = { state: "fresh"; age_s: number } | { state: "stale"; age_s: number } | { state: "future_dated" };

export interface OfferView {
  part: PartKey;
  source: string;
  supplier_pn: string | null;
  stock: number | null;
  unit_price: string | null;
  retrieved_at_unix_s: number;
  freshness: Freshness;
  terms_note: string;
}

export interface SourcingLine {
  component_id: string;
  value: string;
  designators: string[];
  quantity_per_board: number;
  quantity_needed: number;
  manufacturer: string | null;
  mpn: string | null;
  offers: OfferView[];
  inventory: InventoryState;
  covering_sources: string[];
  alternates: { display: string; inventory: InventoryState; covering_sources: string[] }[];
  second_source: boolean;
  lifecycle: string[];
  lifecycle_risk: boolean;
  unit_price: string | null;
  procurement: Procurement;
  reasons: string[];
}

export type Cost =
  | { state: "total"; currency: string; amount: number }
  | { state: "incomplete"; currency: string; lines_without_price: number }
  | { state: "not_requested" };

export interface SourcingReport {
  generated_at_unix_s: number;
  revision: number;
  policy: { boards: number; offer_max_age_s: number; currency: string | null };
  lines: SourcingLine[];
  summary: { lines: number; ready: number; at_risk: number; blocked: number };
  cost: Cost;
  sources_not_ready: { source: string; status: string }[];
  limitations: string[];
}

/** The `library_query` envelope: the tool's result plus every source asked, with its status. */
export interface LibraryQueryResult<T> {
  result: T;
  now_unix_s: number;
  sources: { id: string; status: string; terms: string }[];
  part_list_import: unknown;
}

const INVENTORY: Record<InventoryState, string> = {
  covered: "covered",
  short: "short",
  out_of_stock: "out of stock",
  stock_not_stated: "stock not stated",
  stale_only: "stale offers only",
  no_offer: "no offer",
  not_found: "not found",
};

const PROCUREMENT: Record<Procurement, string> = {
  ready: "ready (two fresh sources)",
  at_risk: "AT RISK",
  blocked: "BLOCKED",
};

function costText(c: Cost): string {
  switch (c.state) {
    case "total":
      return `${c.amount.toFixed(2)} ${c.currency}`;
    case "incomplete":
      return `incomplete: ${c.lines_without_price} line(s) without a fresh price (${c.currency})`;
    case "not_requested":
      return "not requested (no currency given)";
  }
}

/** A whole number of at least `min` typed by the person, or null when it is not one. */
function wholeNumber(text: string, min: number): number | null {
  if (!/^\d+$/.test(text.trim())) return null;
  const n = Number(text.trim());
  return Number.isSafeInteger(n) && n >= min ? n : null;
}

export function SourcingPanel({ revision }: { revision: number }) {
  const [boards, setBoards] = useState("1");
  const [maxAgeDays, setMaxAgeDays] = useState("");
  const [currency, setCurrency] = useState("");
  const [partList, setPartList] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [out, setOut] = useState<LibraryQueryResult<SourcingReport> | null>(null);

  const nBoards = wholeNumber(boards, 1);
  const days = wholeNumber(maxAgeDays, 0);
  const ready = nBoards !== null && days !== null && !busy;

  const run = async () => {
    if (nBoards === null || days === null) return;
    setBusy(true);
    try {
      setError(null);
      const args: Record<string, unknown> = { boards: nBoards, offer_max_age_s: days * 86_400 };
      if (currency.trim()) args.currency = currency.trim();
      if (partList.trim()) args.part_list_path = partList.trim();
      setOut(await api.libraryQuery<SourcingReport>("library_sourcing_report", args));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const report = out?.result;
  return (
    <section className="mfg" aria-label="Sourcing report">
      <h2>Sourcing report</h2>
      <p className="muted">
        Stock and price as each source stated them when retrieved. Nothing is reserved or ordered. A line is
        ready only with two fresh sources covering the quantity.
      </p>
      <label>
        Boards to build <input aria-label="Boards to build" value={boards} onChange={(e) => setBoards(e.target.value)} />
      </label>
      <label>
        Oldest offer to trust (days){" "}
        <input aria-label="Oldest offer to trust (days)" value={maxAgeDays} onChange={(e) => setMaxAgeDays(e.target.value)} />
      </label>
      <label>
        Currency (optional) <input aria-label="Currency" value={currency} onChange={(e) => setCurrency(e.target.value)} />
      </label>
      <label>
        Part list file (optional, .csv or .json){" "}
        <input aria-label="Part list file" value={partList} onChange={(e) => setPartList(e.target.value)} />
      </label>
      <button type="button" disabled={!ready} onClick={() => void run()}>
        {busy ? "Running…" : "Run sourcing report"}
      </button>
      {days === null && <p className="muted">State the oldest offer age to trust; there is no default.</p>}
      {error && (
        <p role="alert" className="error">
          {error}
        </p>
      )}
      {report && out && (
        <>
          {report.revision !== revision && (
            <p role="status" className="error">
              This report is for revision {report.revision}; the design is now at revision {revision}. Run it again.
            </p>
          )}
          <h3>
            Revision {report.revision} · {report.summary.lines} line(s): {report.summary.ready} ready, {report.summary.at_risk}{" "}
            at risk, {report.summary.blocked} blocked
          </h3>
          <p>Cost: {costText(report.cost)}</p>
          <ul aria-label="Part sources">
            {out.sources.map((s) => (
              <li key={s.id}>
                {s.id}: {s.status}
              </li>
            ))}
          </ul>
          <table aria-label="Sourcing lines">
            <thead>
              <tr>
                <th>Designators</th>
                <th>Part</th>
                <th>Needed</th>
                <th>Inventory</th>
                <th>Covering sources</th>
                <th>Status</th>
                <th>Why</th>
              </tr>
            </thead>
            <tbody>
              {report.lines.map((l) => (
                <tr key={`${l.component_id}|${l.value}`}>
                  <td>{l.designators.join(", ")}</td>
                  <td>{l.mpn ? `${l.manufacturer ?? "?"} ${l.mpn}` : `${l.value} (no MPN)`}</td>
                  <td>{l.quantity_needed}</td>
                  <td>{INVENTORY[l.inventory]}</td>
                  <td>{l.covering_sources.length ? l.covering_sources.join(", ") : "none"}</td>
                  <td>{PROCUREMENT[l.procurement]}</td>
                  <td>{l.reasons.join("; ")}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <details>
            <summary>Limitations</summary>
            <ul>
              {report.limitations.map((m) => (
                <li key={m}>{m}</li>
              ))}
            </ul>
          </details>
        </>
      )}
    </section>
  );
}
