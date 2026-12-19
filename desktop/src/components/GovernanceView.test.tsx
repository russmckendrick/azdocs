import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { GovernanceView } from "./GovernanceView";
import { DEFAULT_LABELS } from "../labels";
import { fill } from "../format";
import { mockEstate } from "../mock-data";

vi.mock("../api", async () => (await import("../api-mock")).apiMock());

const common = DEFAULT_LABELS.common;

describe("GovernanceView", () => {
  it("says when the key and group summaries were cut short", () => {
    const estate = {
      ...mockEstate,
      governance: {
        ...mockEstate.governance,
        topKeysTotal: 40,
        worstGroupsTotal: 9,
      },
    };
    render(
      <GovernanceView
        onOpenResource={vi.fn()}
        estate={estate}
        requiredTags={["env"]}
        onOpenResults={vi.fn()}
      />,
    );

    expect(
      screen.getByText(
        fill(common.governance.top_keys_note, {
          shown: estate.governance.topKeys.length,
          total: 40,
        }),
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        fill(common.governance.worst_groups_note, {
          shown: estate.governance.worstGroups.length,
          total: 9,
        }),
      ),
    ).toBeInTheDocument();
  });

  it("filters stored tags and opens the exact resource", () => {
    const open = vi.fn();
    const words = DEFAULT_LABELS.desktop.governance;
    render(
      <GovernanceView
        onOpenResource={open}
        estate={mockEstate}
        requiredTags={[]}
        onOpenResults={vi.fn()}
      />,
    );
    const register = within(
      screen.getByRole("region", { name: words.tag_register }),
    );
    fireEvent.click(screen.getByRole("button", { name: /^Untagged/ }));
    expect(register.getAllByRole("button")).toHaveLength(
      mockEstate.tagCoverage.untagged,
    );
    const resource = mockEstate.resources.find(
      (r) => !Object.keys(r.tags ?? {}).length,
    )!;
    fireEvent.click(
      register.getByRole("button", { name: new RegExp(resource.name) }),
    );
    expect(open).toHaveBeenCalledWith(resource.id);
    fireEvent.click(screen.getByRole("button", { name: /^Tagged/ }));
    fireEvent.change(register.getByRole("searchbox"), {
      target: { value: "PLATFORM" },
    });
    expect(register.getAllByText("platform").length).toBe(
      mockEstate.tagCoverage.tagged,
    );
  });

  it("does not claim compliance when the snapshot has no recorded tag misses", () => {
    const words = DEFAULT_LABELS.desktop.governance;
    const estate = {
      ...mockEstate,
      findings: [],
      governance: {
        ...mockEstate.governance,
        worstGroups: [],
        worstGroupsTotal: 0,
        nonCompliant: 0,
      },
    };
    render(
      <GovernanceView
        estate={estate}
        requiredTags={[]}
        onOpenResource={vi.fn()}
        onOpenResults={vi.fn()}
      />,
    );
    expect(screen.getByText(words.not_enforced)).toBeInTheDocument();
    expect(screen.getByText(words.all_clear)).toBeInTheDocument();
  });

  it("opens a group's governance findings through the result chip", () => {
    const onOpenResults = vi.fn();
    render(
      <GovernanceView
        onOpenResource={vi.fn()}
        estate={mockEstate}
        requiredTags={["env"]}
        onOpenResults={onOpenResults}
      />,
    );
    const group = mockEstate.governance.worstGroups[0];

    fireEvent.click(screen.getByRole("button", { name: group.name }));

    expect(onOpenResults).toHaveBeenCalledWith(
      expect.objectContaining({
        view: "findings",
        filter: expect.objectContaining({
          category: "governance",
          resourceGroup: group.name.toLowerCase(),
        }),
      }),
    );
    fireEvent.click(
      screen.getByRole("button", {
        name: new RegExp(DEFAULT_LABELS.desktop.governance.governance_findings),
      }),
    );
    expect(onOpenResults).toHaveBeenLastCalledWith({
      view: "findings",
      label: DEFAULT_LABELS.desktop.governance.governance_findings,
      filter: { category: "governance" },
    });
  });
});
