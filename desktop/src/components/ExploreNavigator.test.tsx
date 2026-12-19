import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { atlasEstate } from "../fixtures/atlas-estate";
import { DEFAULT_LABELS } from "../labels";
import { mockEstate, mockNetwork } from "../mock-data";
import { ExploreNavigator } from "./ExploreNavigator";
import { buildFallbackTopology } from "./topology-fallback";
import { startingGroup } from "./topology-view-state";
import { cameraProfile } from "./topology-layout";

const words = DEFAULT_LABELS.desktop.topology;
function handlers() {
  return { onClose: vi.fn(), onGroup: vi.fn(), onResource: vi.fn(), onTrace: vi.fn(), onEstate: vi.fn() };
}

describe("Explore navigator", () => {
  it("unit_starts_on_the_same_connected_group_when_snapshot_order_changes", () => {
    const reversed = [...mockEstate.resourceGroupSummaries].reverse();
    const group = startingGroup(mockEstate);
    expect(group?.name).toBe("rg-app");
    expect(startingGroup({ ...mockEstate, resourceGroupSummaries: reversed })).toBe(group);
    expect(startingGroup({ ...mockEstate, resourceGroupSummaries: [] })).toBeUndefined();
  });

  it("unit_searches_the_whole_snapshot_when_only_the_first_page_is_mounted", () => {
    const estate = atlasEstate();
    const actions = handlers();
    const { container } = render(<ExploreNavigator estate={estate} hidden={false} {...actions} />);
    expect(container.querySelectorAll(".explore-group")).toHaveLength(35);
    const search = screen.getByRole("searchbox", { name: words.search_objects });
    fireEvent.change(search, { target: { value: "RG-Service-05000" } });
    fireEvent.click(screen.getByText("rg-service-05000"));
    expect(actions.onGroup).toHaveBeenCalledWith(estate.resourceGroupSummaries[4999].id);
    fireEvent.change(search, { target: { value: "vm-5000-4" } });
    fireEvent.click(screen.getByText("vm-5000-4"));
    expect(actions.onResource).toHaveBeenCalledWith(estate.resources.at(-1)?.id);
  });

  it("unit_traces_the_original_connector_when_search_narrows_the_list", () => {
    const group = startingGroup(mockEstate)!;
    const graph = buildFallbackTopology(
      mockEstate,
      {
        mode: { kind: "group", groupId: group.id },
        scope: { subscriptions: [], azureTypes: [], showUnconnected: true },
      },
      mockNetwork,
    );
    const actions = handlers();
    render(
      <ExploreNavigator estate={mockEstate} graph={graph} currentGroup={group} hidden={false} {...actions} />,
    );
    fireEvent.click(screen.getByText(words.connection_list));
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "sql-prod" } });
    fireEvent.click(screen.getByText("sql-prod"));
    const targetId = graph.nodes.find((n) => n.name === "sql-prod")!.id;
    expect(actions.onTrace).toHaveBeenCalledWith(graph.links.findIndex((link) => link.targetId === targetId));
  });

  it("unit_permits_a_wide_camera_fit_when_a_connection_spans_hundreds_of_rows", () => {
    const profile = cameraProfile("estate", "connection", 2, { width: 1200, height: 750 });
    expect(profile.minZoom * 100000 + 2 * profile.padding).toBeLessThan(750);
  });
});
