import { describe, expect, it, vi } from "vitest";
import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { FindingsView } from "./FindingsView";
import { fill } from "../format";
import { DEFAULT_LABELS } from "../labels";
import * as api from "../api";
import { mockEstate } from "../mock-data";

vi.mock("../api", async () => (await import("../api-mock")).apiMock());

const words = DEFAULT_LABELS.desktop.findings;
const common = DEFAULT_LABELS.common;

function rows() {
  return within(
    screen.getByRole("list", { name: words.list_aria }),
  ).queryAllByRole("listitem");
}

describe("FindingsView", () => {
  it("filters by severity box, search and an exact resource selection", () => {
    const { rerender } = render(
      <FindingsView estate={mockEstate} search="" onOpenResource={vi.fn()} />,
    );
    expect(rows()).toHaveLength(mockEstate.findings.length);

    const tally = within(screen.getByLabelText(words.severity_counts_aria));
    fireEvent.click(
      tally.getByRole("button", {
        name: new RegExp(common.severity.high.label),
      }),
    );
    expect(rows()).toHaveLength(
      mockEstate.findings.filter((f) => f.severity === "high").length,
    );
    fireEvent.click(
      tally.getByRole("button", {
        name: new RegExp(common.severity.high.label),
      }),
    );

    const needle = mockEstate.findings[0].title.split(" ")[0];
    rerender(
      <FindingsView
        estate={mockEstate}
        search={needle}
        onOpenResource={vi.fn()}
      />,
    );
    expect(rows().length).toBeGreaterThan(0);
    expect(rows().length).toBeLessThan(mockEstate.findings.length);
    expect(
      rows().every((row) =>
        row.textContent?.toLowerCase().includes(needle.toLowerCase()),
      ),
    ).toBe(true);

    const target = mockEstate.findings.find((f) => f.resourceId)!;
    rerender(
      <FindingsView
        estate={mockEstate}
        search=""
        onOpenResource={vi.fn()}
        dashboardFilter={{ resourceIds: [target.resourceId!] }}
      />,
    );
    expect(rows()).toHaveLength(
      mockEstate.findings.filter((f) => f.resourceId === target.resourceId)
        .length,
    );
  });

  it("counts the incoming scope before applying the local severity filter", () => {
    const finding = mockEstate.findings[0];
    render(
      <FindingsView
        estate={mockEstate}
        search=""
        onOpenResource={vi.fn()}
        dashboardFilter={{ queryName: finding.queryName }}
      />,
    );
    const tally = within(screen.getByLabelText(words.severity_counts_aria));
    const count = tally.getByRole("button", {
      name: new RegExp(common.severity[finding.severity].label),
    });
    expect(count).toHaveTextContent("1");
    fireEvent.click(
      tally.getByRole("button", {
        name: new RegExp(common.severity.info.label),
      }),
    );
    expect(rows()).toHaveLength(0);
    expect(count).toHaveTextContent("1");
    fireEvent.click(count);
    expect(rows()).toHaveLength(1);
  });

  it("opens the evidence inspector for a finding and links to its resource", () => {
    const onOpenResource = vi.fn();
    render(
      <FindingsView
        estate={mockEstate}
        search=""
        onOpenResource={onOpenResource}
      />,
    );
    const first = mockEstate.findings.find((f) => f.resourceId)!;

    fireEvent.click(
      screen.getByRole("button", { name: new RegExp(first.title) }),
    );

    expect(screen.getByText(words.stored_evidence)).toBeInTheDocument();
    const inspector = screen.getByRole("complementary", {
      name: words.stored_evidence,
    });
    const resource = mockEstate.resources.find(
      (resource) => resource.id === first.resourceId,
    )!;
    fireEvent.click(
      within(inspector).getByRole("button", {
        name: new RegExp(resource.name),
      }),
    );
    expect(onOpenResource).toHaveBeenCalledWith(first.resourceId);
  });

  it("filters the current category by stored evidence", () => {
    render(
      <FindingsView estate={mockEstate} search="" onOpenResource={vi.fn()} />,
    );
    fireEvent.click(screen.getByRole("button", { name: /^Networking/ }));
    fireEvent.change(screen.getByRole("searchbox", { name: words.search }), {
      target: { value: "allow-ssh" },
    });
    expect(rows()).toHaveLength(1);
    expect(rows()[0]).toHaveTextContent(mockEstate.findings[1].title);
  });

  it("moves between findings, shows raw evidence and returns focus on Escape", () => {
    render(
      <FindingsView estate={mockEstate} search="" onOpenResource={vi.fn()} />,
    );
    const first = within(rows()[0]).getByRole("button");
    fireEvent.keyDown(first, { key: "ArrowDown" });
    const second = within(rows()[1]).getByRole("button");
    expect(second).toHaveFocus();
    fireEvent.click(screen.getByRole("button", { name: words.raw }));
    expect(
      screen.getByRole("complementary", { name: words.stored_evidence }),
    ).toHaveTextContent('"ruleName": "allow-ssh"');
    fireEvent.keyDown(window, { key: "Escape" });
    expect(
      screen.queryByRole("complementary", { name: words.stored_evidence }),
    ).toBeNull();
    expect(second).toHaveFocus();
  });

  it("copies the resource ids of ticked findings and saves them as csv", async () => {
    render(
      <FindingsView estate={mockEstate} search="" onOpenResource={vi.fn()} />,
    );
    const copy = screen.getByRole("button", {
      name: new RegExp(words.copy_ids),
    });
    expect(copy).toBeDisabled();

    fireEvent.click(screen.getByRole("checkbox", { name: words.select_all }));
    expect(screen.getByRole("status")).toHaveTextContent(
      String(mockEstate.findings.length),
    );

    fireEvent.click(copy);
    await waitFor(() => expect(api.copyText).toHaveBeenCalled());
    const ids = new Set(
      mockEstate.findings.flatMap((f) => (f.resourceId ? [f.resourceId] : [])),
    );
    expect(screen.getByRole("status")).toHaveTextContent(
      fill(words.copied, { count: ids.size }),
    );
    expect(vi.mocked(api.copyText).mock.calls[0][0].split("\n")).toHaveLength(
      ids.size,
    );

    fireEvent.click(
      screen.getByRole("button", { name: new RegExp(words.export_csv) }),
    );
    await waitFor(() => expect(api.saveTextFile).toHaveBeenCalled());
    const [name, csv] = vi.mocked(api.saveTextFile).mock.calls[0];
    expect(name).toBe(words.csv_name);
    expect(csv.split("\n")[0]).toContain(common.columns.severity);
  });
});
