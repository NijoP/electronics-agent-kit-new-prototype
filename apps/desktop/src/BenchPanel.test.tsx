// M9.8 (ADR-0076, ADR-0077): the Bench panel shows the engine's bench log and comparison as they
// are (BLOCKED with nothing recorded, UNKNOWN when EAK has no prediction) and records only through
// RecordBenchMeasurement and RecordLesson, as the person who typed their name.
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { BenchPanel } from "./BenchPanel";
import { PERSON_KEY } from "./RequirementsPanel";
import type { BenchView, Command } from "./types";

afterEach(() => {
  cleanup();
  localStorage.removeItem(PERSON_KEY);
});

const base: BenchView = {
  project_id: "prj_1",
  revision: 3,
  input_sha256: "cd".repeat(32),
  status: "BLOCKED",
  comparisons: [],
  unmeasured: [],
  lessons: [],
  source: "copper-network model (DRC-028)",
  limitations: ["EAK measures nothing"],
  measurements: [],
};

const type = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });

describe("BenchPanel", () => {
  it("is BLOCKED with nothing recorded, says entry is a person's, and records a measurement as that person", async () => {
    const onCommand = vi.fn(async (_: Command) => true);
    render(<BenchPanel revision={3} busy={false} onCommand={onCommand} load={async () => base} />);
    const status = await screen.findByLabelText("Comparison status");
    expect(status.textContent).toContain("BLOCKED");
    expect(document.querySelector('[data-human-only="1"]')!.textContent).toContain("refuses them from an agent");
    const record = screen.getByRole("button", { name: "Record measurement" }) as HTMLButtonElement;
    expect(record.disabled).toBe(true);
    expect(screen.getByText(/Needs your name, board serial/)).toBeTruthy();
    type("Your name", "A. Engineer");
    type("Board serial", "SN-001");
    fireEvent.click(screen.getByRole("button", { name: "Built from this revision (r3)" }));
    type("Net", "VIN");
    type("Sink pad", "R1.1");
    type("Current (A)", "0.5");
    type("Measured drop (V)", "0.012");
    expect(record.disabled).toBe(true); // no uncertainty yet
    type("Uncertainty (V)", "0.002");
    type("Instrument", "bench DMM");
    expect(record.disabled).toBe(false);
    fireEvent.click(record);
    await waitFor(() => expect(onCommand).toHaveBeenCalledOnce());
    expect(onCommand.mock.calls[0][0]).toEqual({
      type: "RecordBenchMeasurement",
      measurement: { board_serial: "SN-001", revision: 3, input_sha256: "cd".repeat(32), net: "VIN", to: "R1.1", current_a: 0.5, measured_v: 0.012, uncertainty_v: 0.002, instrument: "bench DMM", operator: "A. Engineer", measured_at: "" },
    });
    expect(localStorage.getItem(PERSON_KEY)).toBe("A. Engineer");
  });

  it("shows a measurement EAK cannot predict as UNKNOWN with its reason, and records a lesson", async () => {
    localStorage.setItem(PERSON_KEY, "A. Engineer");
    const view: BenchView = {
      ...base,
      status: "MEASURED",
      comparisons: [{ board_serial: "SN-001", net: "VIN", to: "R1.1", measured_v: 0.012, uncertainty_v: 0.002, predicted_v: null, difference_v: null, agreement: "UNKNOWN", reason: "VIN has no copper path", recorded: true }],
      measurements: [{ measurement: { board_serial: "SN-001", revision: 3, input_sha256: "cd".repeat(32), net: "VIN", to: "R1.1", current_a: 0.5, measured_v: 0.012, uncertainty_v: 0.002, instrument: "bench DMM", operator: "A. Engineer", measured_at: "" }, recorded_revision: 4, recorded_at_ms: 1 }],
    };
    const onCommand = vi.fn(async (_: Command) => true);
    render(<BenchPanel revision={4} busy={false} onCommand={onCommand} load={async () => view} />);
    const row = await waitFor(() => document.querySelector<HTMLElement>('li[data-agreement="UNKNOWN"]')!);
    expect(row.textContent).toContain("UNKNOWN: no prediction");
    expect(row.textContent).toContain("VIN has no copper path");
    expect(row.textContent).not.toContain("predicted");
    expect(row.textContent).toContain("bench DMM");
    const record = screen.getByRole("button", { name: "Record lesson" }) as HTMLButtonElement;
    expect(record.disabled).toBe(true);
    fireEvent.change(screen.getByLabelText("Lesson kind"), { target: { value: "failure" } });
    type("Lesson text", "Q1 overheated at 1 A");
    type("Finding ids", "DRC-028-ab12, THERM-001-cd34");
    fireEvent.click(record);
    await waitFor(() => expect(onCommand).toHaveBeenCalledOnce());
    expect(onCommand.mock.calls[0][0]).toEqual({ type: "RecordLesson", kind: "failure", text: "Q1 overheated at 1 A", board_serial: null, finding_ids: ["DRC-028-ab12", "THERM-001-cd34"], author: "A. Engineer" });
  });
});
