// Sourcing report panel (M5.9) against a mocked Tauri IPC: it runs only once the person states the
// oldest offer age (there is no default), sends the harness tool name and arguments through
// `library_query`, shows blocked lines and sources that are not connected as they are, and says
// when the report is for an older revision. The Rust side is tested headless in
// src-tauri/tests/parts_ipc.rs.
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { type LibraryQueryResult, type SourcingReport, SourcingPanel } from "./library/SourcingPanel";

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];

const reply: LibraryQueryResult<SourcingReport> = {
  now_unix_s: 1_795_000_000,
  sources: [
    { id: "eak-builtin", status: "ready", terms: "built-in library" },
    { id: "lcsc", status: "not connected", terms: "needs setup" },
  ],
  part_list_import: null,
  result: {
    generated_at_unix_s: 1_795_000_000,
    revision: 4,
    policy: { boards: 3, offer_max_age_s: 7 * 86_400, currency: null },
    lines: [
      {
        component_id: "AMS1117-3.3_SOT-223",
        value: "AMS1117-3.3",
        designators: ["U1"],
        quantity_per_board: 1,
        quantity_needed: 3,
        manufacturer: "Advanced Monolithic Systems",
        mpn: "AMS1117-3.3",
        offers: [],
        inventory: "no_offer",
        covering_sources: [],
        alternates: [],
        second_source: false,
        lifecycle: [],
        lifecycle_risk: false,
        unit_price: null,
        procurement: "blocked",
        reasons: ["no source states an offer"],
      },
    ],
    summary: { lines: 1, ready: 0, at_risk: 0, blocked: 1 },
    cost: { state: "not_requested" },
    sources_not_ready: [{ source: "lcsc", status: "not connected" }],
    limitations: ["stock and price are each source's statement at its retrieval time; nothing is reserved or ordered"],
  },
};

beforeEach(() => {
  calls = [];
  mockIPC((cmd, payload) => {
    calls.push({ cmd, args: (payload ?? {}) as Record<string, unknown> });
    if (cmd === "library_query") return reply;
    throw new Error(`unexpected ${cmd}`);
  });
});

afterEach(() => {
  cleanup();
  clearMocks();
});

describe("SourcingPanel", () => {
  it("needs a stated offer age, then runs the harness report and shows blocked lines as blocked", async () => {
    render(<SourcingPanel revision={4} />);
    const run = screen.getByRole("button", { name: "Run sourcing report" });
    expect(run).toHaveProperty("disabled", true);
    fireEvent.change(screen.getByLabelText("Boards to build"), { target: { value: "3" } });
    fireEvent.change(screen.getByLabelText("Oldest offer to trust (days)"), { target: { value: "7" } });
    expect(run).toHaveProperty("disabled", false);
    fireEvent.click(run);
    await screen.findByRole("table", { name: "Sourcing lines" });
    expect(calls).toEqual([
      { cmd: "library_query", args: { tool: "library_sourcing_report", args: { boards: 3, offer_max_age_s: 604_800 } } },
    ]);
    expect(screen.getByText("BLOCKED")).toBeTruthy();
    expect(screen.getByText("no offer")).toBeTruthy();
    expect(screen.getByText("lcsc: not connected")).toBeTruthy();
    expect(screen.getByText(/not requested/)).toBeTruthy();
    expect(screen.queryByText(/Run it again/)).toBeNull();
  });

  it("says when the report is for an older revision", async () => {
    render(<SourcingPanel revision={5} />);
    fireEvent.change(screen.getByLabelText("Oldest offer to trust (days)"), { target: { value: "1" } });
    fireEvent.click(screen.getByRole("button", { name: "Run sourcing report" }));
    expect(await screen.findByText(/for revision 4; the design is now at revision 5/)).toBeTruthy();
  });

  it("refuses a build quantity that is not a whole number of at least one", () => {
    render(<SourcingPanel revision={4} />);
    fireEvent.change(screen.getByLabelText("Oldest offer to trust (days)"), { target: { value: "7" } });
    fireEvent.change(screen.getByLabelText("Boards to build"), { target: { value: "0" } });
    expect(screen.getByRole("button", { name: "Run sourcing report" })).toHaveProperty("disabled", true);
    fireEvent.change(screen.getByLabelText("Boards to build"), { target: { value: "2.5" } });
    expect(screen.getByRole("button", { name: "Run sourcing report" })).toHaveProperty("disabled", true);
    expect(calls).toEqual([]);
  });
});
