import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { DEFAULT_LABELS } from "../labels";
import { mockEstate } from "../mock-data";
import { RegionsView } from "./RegionsView";

const words = DEFAULT_LABELS.desktop.regions;
describe("Regions", () => {
  it("carries paired-region selection across projections into Estate", () => {
    const open = vi.fn();
    render(<RegionsView estate={mockEstate} onOpenResults={open} />);
    expect(
      screen.getByRole("heading", { name: "UK South" }),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "UK West" }));
    fireEvent.click(screen.getByRole("button", { name: words.map }));
    expect(
      screen.getByRole("heading", { name: "UK West" }),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: words.open_resources }));
    expect(open).toHaveBeenCalledWith({
      view: "estate",
      label: "UK West",
      filter: { location: "ukwest" },
    });
  });

  it("keeps the catalogue searchable for a snapshot with only global resources", () => {
    const open = vi.fn();
    render(
      <RegionsView
        estate={{
          ...mockEstate,
          resources: [],
          locations: [{ name: "global", count: 1 }],
        }}
        onOpenResults={open}
      />,
    );
    expect(screen.getByText(words.empty_title)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /global/i }));
    expect(open).toHaveBeenCalledWith(
      expect.objectContaining({ filter: { location: "global" } }),
    );
    fireEvent.change(screen.getByRole("searchbox"), {
      target: { value: " TOKYO " },
    });
    fireEvent.click(screen.getByText("Japan East"));
    expect(
      screen.getByRole("heading", { name: "Japan East" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: words.open_resources }),
    ).toBeNull();
  });
});
