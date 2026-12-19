import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { EstateExplorer } from "./EstateExplorer";
import { DEFAULT_LABELS } from "../labels";
import { atlasEstate } from "../fixtures/atlas-estate";
import { mockEstate } from "../mock-data";

vi.mock("../api", async () => (await import("../api-mock")).apiMock());

const words = DEFAULT_LABELS.desktop.estate;

function renderExplorer(search = "") {
  const onSelectResource = vi.fn();
  render(
    <EstateExplorer
      estate={mockEstate}
      search={search}
      scope={{}}
      onScopeChange={vi.fn()}
      onSelectResource={onSelectResource}
    />,
  );
  return { onSelectResource };
}

function visibleRows() {
  return within(
    screen.getByRole("listbox", { name: words.list_aria }),
  ).getAllByRole("option");
}

describe("EstateExplorer", () => {
  it("unit_reaches_the_last_group_when_thousands_of_groups_are_paged", () => {
    const estate = atlasEstate();
    const props = {
      estate,
      search: "",
      onSelectResource: vi.fn(),
      onScopeChange: vi.fn(),
      onOpenGroup: vi.fn(),
    };
    const { container, rerender } = render(
      <EstateExplorer {...props} scope={{}} />,
    );
    fireEvent.click(container.querySelector(".tree-disclosure")!);
    expect(container.querySelectorAll(".group-row")).toHaveLength(60);
    expect(container.querySelectorAll(".resource-row")).toHaveLength(200);

    const search = screen.getByRole("searchbox", { name: DEFAULT_LABELS.desktop.overview.atlas.group_search });
    fireEvent.change(search, { target: { value: "rg-service" } });
    expect(container.querySelectorAll(".group-row").length).toBeLessThanOrEqual(
      60,
    );
    fireEvent.change(search, { target: { value: "RG-service-05000" } });
    fireEvent.click(container.querySelector(".group-row .tree-selection")!);
    const last = estate.resourceGroupSummaries.at(-1)!;
    const scope = {
      subscriptionId: last.subscriptionId,
      resourceGroup: last.name,
    };
    expect(props.onScopeChange).toHaveBeenCalledWith(scope);
    rerender(<EstateExplorer {...props} scope={scope} />);
    expect(container.querySelectorAll(".resource-row")).toHaveLength(
      last.resourceCount,
    );
    fireEvent.click(container.querySelector(".open-group-map")!);
    expect(props.onOpenGroup).toHaveBeenCalledWith(last.id);
  });

  it("keeps a fixed page and resets to the first match when filtering", () => {
    const estate = atlasEstate(100);
    const { container } = render(
      <EstateExplorer
        estate={estate}
        search=""
        scope={{}}
        onSelectResource={vi.fn()}
        onScopeChange={vi.fn()}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: words.last_page }));
    expect(container.querySelectorAll(".resource-row")).toHaveLength(100);
    expect(
      container.querySelector(".resource-row:last-child"),
    ).toHaveTextContent("vm-100-4");
    fireEvent.change(
      screen.getByRole("searchbox", { name: words.resource_search }),
      {
        target: { value: "vm-100-0" },
      },
    );
    expect(visibleRows()).toHaveLength(1);
    expect(visibleRows()[0]).toHaveTextContent("vm-100-0");
    fireEvent.click(screen.getByRole("button", { name: words.clear_filters }));
    expect(container.querySelectorAll(".resource-row")).toHaveLength(200);
    expect(
      screen.getByRole("button", { name: words.first_page }),
    ).toBeDisabled();
  });

  it("counts connected and untagged resources from the current scope", () => {
    const estate = atlasEstate(40, 2);
    const { container } = render(
      <EstateExplorer
        estate={estate}
        search=""
        scope={{ subscriptionId: "sub-0" }}
        onSelectResource={vi.fn()}
        onScopeChange={vi.fn()}
      />,
    );
    fireEvent.click(container.querySelector('[data-filter="linked"]')!);
    expect(visibleRows()).toHaveLength(20);
    expect(
      visibleRows().every((row) => row.dataset.resourceId?.endsWith("vm-0")),
    ).toBe(true);
    fireEvent.click(container.querySelector('[data-filter="untagged"]')!);
    expect(visibleRows()).toHaveLength(20);
    expect(container.querySelector(".estate-donut")).toHaveTextContent("0%");
  });

  it("filters by a region in the breakdown and clears it on a second click", () => {
    const { container } = render(
      <EstateExplorer
        estate={mockEstate}
        search=""
        scope={{}}
        onSelectResource={vi.fn()}
        onScopeChange={vi.fn()}
      />,
    );
    fireEvent.click(container.querySelector(".estate-region")!);
    const region = screen.getByRole<HTMLSelectElement>("combobox", {
      name: words.location_filter_aria,
    }).value;
    expect(region).toBeTruthy();
    expect(visibleRows()).toHaveLength(
      mockEstate.resources.filter((r) => r.location === region).length,
    );
    fireEvent.click(container.querySelector(".estate-region")!);
    expect(visibleRows()).toHaveLength(mockEstate.resources.length);
  });

  it("lists every resource and narrows by type", () => {
    renderExplorer();
    expect(visibleRows()).toHaveLength(mockEstate.resources.length);

    fireEvent.change(
      screen.getByRole("combobox", { name: words.type_filter_aria }),
      {
        target: { value: "microsoft.network/virtualnetworks" },
      },
    );

    const vnets = mockEstate.resources.filter(
      (r) => r.azureType === "microsoft.network/virtualnetworks",
    );
    expect(visibleRows()).toHaveLength(vnets.length);
  });

  it("offers the estate's tag keys as a facet and remembers the choice per tenant", () => {
    renderExplorer();
    const facet = screen.getByRole("combobox", { name: words.tag_filter_aria });
    const keys = within(facet)
      .getAllByRole("option")
      .map((option) => option.textContent);
    expect(keys).toEqual([words.all_tags, "env", "owner"]);

    fireEvent.change(facet, { target: { value: "env" } });

    const tagged = mockEstate.resources.filter(
      (r) => r.tags && "env" in r.tags,
    );
    expect(visibleRows()).toHaveLength(tagged.length);
    const stored = JSON.parse(
      window.localStorage.getItem(
        `azdocs-explorer-filters:${mockEstate.tenantId}`,
      )!,
    );
    expect(stored.tagKey).toBe("env");
    expect(
      screen.getByRole("combobox", { name: words.tag_value_aria }),
    ).toBeInTheDocument();
  });

  it("restores a remembered filter and marks the active row", () => {
    window.localStorage.setItem(
      `azdocs-explorer-filters:${mockEstate.tenantId}`,
      JSON.stringify({ locationFilter: "ukwest" }),
    );
    const { onSelectResource } = renderExplorer();

    const rows = visibleRows();
    expect(rows).toHaveLength(
      mockEstate.resources.filter((r) => r.location === "ukwest").length,
    );
    fireEvent.click(rows[0]);

    expect(onSelectResource).toHaveBeenCalledWith(rows[0].dataset.resourceId);
    expect(rows[0]).toHaveAttribute("aria-selected", "true");
  });

  it("searches names, types and tags through the shared matcher", () => {
    renderExplorer("platform");
    expect(visibleRows().length).toBeGreaterThan(0);
    expect(
      visibleRows().every((row) =>
        row.dataset.resourceId?.includes("sub-prod"),
      ),
    ).toBe(true);
  });
});
