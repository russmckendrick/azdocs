import { describe, expect, it, vi } from "vitest";
import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { HistoryView } from "./HistoryView";
import { DEFAULT_LABELS } from "../labels";
import * as api from "../api";
import { mockBootstrap, mockComparison, mockEstate } from "../mock-data";

vi.mock("../api", async () => (await import("../api-mock")).apiMock());

const words = DEFAULT_LABELS.desktop.history;

function renderHistory() {
  render(
    <HistoryView
      bootstrap={mockBootstrap}
      estate={mockEstate}
      previousComparison={mockComparison}
      onLoadSnapshot={vi.fn()}
      onClearResults={vi.fn()}
      onOpenResource={vi.fn()}
    />,
  );
}

describe("HistoryView", () => {
  it("counts added, changed and removed resources and lists the changed fields", () => {
    renderHistory();

    expect(screen.getByText(words.added).previousSibling).toHaveTextContent(
      String(mockComparison.added.length),
    );
    expect(screen.getByText(words.removed).previousSibling).toHaveTextContent(
      String(mockComparison.removed.length),
    );
    const [changedId, fields] = Object.entries(mockComparison.fields)[0];
    const changed = mockEstate.resources.find((r) => r.id === changedId)!;
    const summary = screen.getByText(changed.name).closest("summary")!;
    fireEvent.click(summary);
    for (const change of fields) {
      expect(
        screen.getByText(`${change.field}.${change.path}`),
      ).toBeInTheDocument();
    }
  });

  it("matches changed fields and old values while preserving comparison totals", () => {
    renderHistory();
    const search = screen.getByRole("searchbox", { name: words.search });
    const storage = mockEstate.resources.find(
      (item) => item.id === mockComparison.changed[1],
    )!;
    for (const value of ["minimumTlsVersion", "tls1_0"]) {
      fireEvent.change(search, { target: { value } });
      expect(
        screen.getByRole("button", { name: storage.name }),
      ).toBeInTheDocument();
      expect(
        screen.queryByText(mockComparison.removed[0].split("/").at(-1)!),
      ).not.toBeInTheDocument();
      expect(screen.getByText(words.changed).previousSibling).toHaveTextContent(
        String(mockComparison.changed.length),
      );
    }
    fireEvent.change(search, { target: { value: "no such value" } });
    expect(screen.getByText(words.no_changes)).toBeInTheDocument();
  });

  it("opens a snapshot from the shared resource history plot", () => {
    const onLoadSnapshot = vi.fn();
    render(
      <HistoryView
        bootstrap={mockBootstrap}
        estate={mockEstate}
        previousComparison={mockComparison}
        onLoadSnapshot={onLoadSnapshot}
        onOpenResource={vi.fn()}
        onClearResults={vi.fn()}
      />,
    );
    const plot = screen.getByRole("group", {
      name: DEFAULT_LABELS.desktop.overview.growth_aria,
    });
    const points = within(plot).getAllByRole("button");
    expect(points).toHaveLength(2);
    fireEvent.click(points[0]);
    expect(onLoadSnapshot).toHaveBeenCalledWith(mockComparison.baseSnapshotId);
  });

  it("filters changes by kind without hiding the other comparison evidence", () => {
    renderHistory();
    const added = screen.getByRole("button", { name: new RegExp(words.added) });
    const changed = screen.getByRole("button", {
      name: new RegExp(words.changed),
    });
    const resource = mockEstate.resources.find(
      (r) => r.id === mockComparison.changed[0],
    )!;
    fireEvent.click(added);
    expect(added).toHaveAttribute("aria-pressed", "true");
    expect(screen.queryByText(resource.name)).not.toBeInTheDocument();
    expect(screen.getByText(words.new_findings)).toBeInTheDocument();
    fireEvent.click(changed);
    expect(added).toHaveAttribute("aria-pressed", "false");
    expect(screen.getByText(resource.name)).toBeInTheDocument();
    fireEvent.click(changed);
    expect(changed).toHaveAttribute("aria-pressed", "false");
    expect(
      screen.getByText(mockComparison.removed[0].split("/").at(-1)!),
    ).toBeInTheDocument();
  });

  it("clears the incoming filter when switching away from an Overview selection", () => {
    const onClearResults = vi.fn();
    render(
      <HistoryView
        bootstrap={mockBootstrap}
        estate={mockEstate}
        previousComparison={mockComparison}
        onLoadSnapshot={vi.fn()}
        onOpenResource={vi.fn()}
        dashboardFilter={{ changeKind: "added" }}
        onClearResults={onClearResults}
      />,
    );
    expect(
      screen.getByRole("button", { name: new RegExp(words.added) }),
    ).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(
      screen.getByRole("button", { name: new RegExp(words.changed) }),
    );
    expect(onClearResults).toHaveBeenCalledOnce();
  });

  it("lists new and resolved findings and the trend", () => {
    renderHistory();

    expect(screen.getByText(words.new_findings)).toBeInTheDocument();
    expect(
      screen.getByText(mockComparison.findingsAdded[0].title),
    ).toBeInTheDocument();
    expect(screen.getByText(words.resolved_findings)).toBeInTheDocument();
    expect(screen.getByText(words.trend)).toBeInTheDocument();
    expect(screen.getAllByRole("row")).toHaveLength(
      mockEstate.trend.length +
        1 +
        Object.values(mockComparison.fields).flat().length +
        Object.keys(mockComparison.fields).length,
    );
  });

  it("keeps the last good comparison and says why a new one failed", async () => {
    vi.mocked(api.compareSnapshots).mockRejectedValue(
      new Error("database is locked"),
    );
    renderHistory();
    const older = mockBootstrap.snapshots.find(
      (s) => s.id !== mockEstate.id && s.id !== mockComparison.baseSnapshotId,
    )!;

    fireEvent.change(screen.getByRole("combobox", { name: words.base_aria }), {
      target: { value: older.id },
    });

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("database is locked");
    expect(screen.getByRole("combobox", { name: words.base_aria })).toHaveValue(
      mockComparison.baseSnapshotId,
    );
    expect(screen.getByText(words.added).previousSibling).toHaveTextContent(
      String(mockComparison.added.length),
    );
    fireEvent.click(
      await screen.findByRole("button", {
        name: DEFAULT_LABELS.desktop.shell.dismiss,
      }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("alert")).not.toBeInTheDocument(),
    );
  });
});
