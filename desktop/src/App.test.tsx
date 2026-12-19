import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/react";
import App from "./App";
import { DEFAULT_LABELS } from "./labels";
import * as api from "./api";
import { fill } from "./format";
import { mockBootstrap, mockEstate } from "./mock-data";

vi.mock("./api", async () => (await import("./api-mock")).apiMock());

const words = DEFAULT_LABELS.desktop;
const trigger = () =>
  screen.getByRole("button", { name: new RegExp(words.nav.switch_workspace) });
const picker = () =>
  within(screen.getByRole("dialog", { name: words.nav.switch_workspace }));
const loaded = () => screen.findByText(`v${mockBootstrap.appVersion}`);

describe("App shell", () => {
  beforeEach(() => {
    delete document.documentElement.dataset.theme;
  });

  it("shows the empty workspace when no snapshot is stored", async () => {
    vi.mocked(api.getBootstrap).mockResolvedValueOnce({
      ...mockBootstrap,
      snapshots: [],
      latestSnapshotId: null,
    });

    render(<App />);

    expect(
      await screen.findByRole("heading", { name: words.shell.empty_title }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: words.shell.open_database }),
    ).toBeInTheDocument();
    expect(api.getSnapshot).not.toHaveBeenCalled();
  });

  it("opens the latest snapshot, lists the navigation and names the version", async () => {
    render(<App />);

    await loaded();
    expect(screen.getByRole("img", { name: "azdocs" })).toBeInTheDocument();
    expect(trigger()).toHaveTextContent(words.nav.overview);
    fireEvent.click(trigger());
    expect(
      picker().getByRole("button", { name: words.nav.estate }),
    ).toBeInTheDocument();
    expect(api.getSnapshot).toHaveBeenCalledWith(
      mockBootstrap.latestSnapshotId,
    );
    expect(
      await screen.findByText(`v${mockBootstrap.appVersion}`),
    ).toBeInTheDocument();
    // The comparison is asked for after the estate, never as part of it.
    expect(api.compareSnapshots).toHaveBeenCalled();
  });

  it("opens the resources behind a governance meter and returns to Governance", async () => {
    const { container } = render(<App />);
    await loaded();
    fireEvent.click(trigger());
    fireEvent.click(
      picker().getByRole("button", { name: words.nav.governance }),
    );
    const coverage = async () =>
      within(
        await screen.findByRole("complementary", {
          name: DEFAULT_LABELS.common.columns.coverage,
        }),
      );
    const key = mockEstate.governance.topKeys[0];
    fireEvent.click(
      (await coverage()).getByRole("button", { name: new RegExp(key.key) }),
    );
    expect(container.querySelectorAll(".resource-row")).toHaveLength(key.count);
    const back = fill(words.nav.back_to, { target: words.nav.governance });
    fireEvent.click(screen.getByRole("button", { name: back }));
    expect(
      screen.getByRole("heading", { name: words.governance.title }),
    ).toBeInTheDocument();
    const subscription = mockEstate.governance.subscriptions[0];
    fireEvent.click(
      (await coverage()).getByRole("button", {
        name: new RegExp(subscription.displayName),
      }),
    );
    expect(container.querySelectorAll(".resource-row")).toHaveLength(
      mockEstate.resources.filter(
        (r) => r.subscriptionId === subscription.subscriptionId,
      ).length,
    );
  });

  it("prioritises workspace names and keeps the menu search separate from the resource query", async () => {
    render(<App />);
    await loaded();
    fireEvent.keyDown(window, { ctrlKey: true, key: "j" });
    const field = picker().getByRole("searchbox");
    expect(field).toHaveFocus();
    fireEvent.change(field, { target: { value: "ESTATE" } });
    expect(picker().queryByText(words.nav.overview)).toBeNull();
    fireEvent.keyDown(field, { key: "Enter" });
    expect(trigger()).toHaveTextContent(words.nav.estate);
    expect(trigger()).toHaveFocus();
    fireEvent.click(trigger());
    const next = picker().getByRole("searchbox");
    expect(next).toHaveValue("");
    fireEvent.change(next, { target: { value: "tags" } });
    fireEvent.keyDown(next, { key: "Enter" });
    expect(trigger()).toHaveTextContent(words.nav.governance);
    expect(
      screen.getByRole("combobox", { name: words.shell.search_aria }),
    ).toHaveValue("");
  });

  it("moves across the two workspace groups and restores focus on Escape", async () => {
    render(<App />);
    await loaded();
    fireEvent.click(trigger());
    const menu = picker();
    const field = menu.getByRole("searchbox");
    fireEvent.keyDown(field, { key: "ArrowDown" });
    const current = menu.getByRole("button", { current: "page" });
    expect(current).toHaveFocus();
    fireEvent.keyDown(current, { key: "ArrowRight" });
    const findings = menu.getByRole("button", { name: words.nav.findings });
    expect(findings).toHaveFocus();
    fireEvent.keyDown(findings, { key: "Escape" });
    expect(trigger()).toHaveFocus();
    expect(trigger()).toHaveAttribute("aria-expanded", "false");
    expect(trigger()).toHaveTextContent(words.nav.overview);
  });

  it("ignores workspace shortcuts in dialogs and dismisses the switcher on outside clicks", async () => {
    render(<App />);
    await loaded();
    fireEvent.keyDown(window, { metaKey: true, key: "6" });
    expect(trigger()).toHaveTextContent(words.nav.governance);
    fireEvent.click(trigger());
    fireEvent.change(picker().getByRole("searchbox"), {
      target: { value: "nonesuch" },
    });
    expect(picker().getByRole("status")).toHaveTextContent(
      words.nav.no_workspace,
    );
    fireEvent.pointerDown(document.body);
    expect(trigger()).toHaveAttribute("aria-expanded", "false");
    fireEvent.click(trigger());
    fireEvent.click(
      picker().getByRole("button", { name: words.shell.shortcuts }),
    );
    expect(
      screen.getByRole("dialog", { name: words.shortcuts.title }),
    ).toBeVisible();
    fireEvent.keyDown(window, { metaKey: true, key: "1" });
    expect(trigger()).toHaveTextContent(words.nav.governance);
  });

  it("keeps a pinned sidebar in sync with the switcher", async () => {
    render(<App />);
    await loaded();
    fireEvent.keyDown(window, { metaKey: true, key: "7" });
    fireEvent.click(trigger());
    fireEvent.click(picker().getByRole("button", { name: words.nav.pin }));
    const side = within(
      screen.getByRole("navigation", { name: words.shell.primary_navigation }),
    );
    expect(side.getByRole("button", { current: "page" })).toHaveTextContent(
      words.nav.history,
    );
    fireEvent.click(side.getByRole("button", { name: words.nav.governance }));
    expect(trigger()).toHaveTextContent(words.nav.governance);
    fireEvent.click(side.getByRole("button", { name: words.nav.unpin }));
    expect(
      screen.queryByRole("navigation", {
        name: words.shell.primary_navigation,
      }),
    ).toBeNull();
  });

  it("focuses the search on mod+K and opens the shortcuts on mod+/", async () => {
    render(<App />);
    await loaded();

    fireEvent.keyDown(window, { key: "k", metaKey: true });
    expect(document.activeElement).toBe(
      screen.getByRole("combobox", { name: words.shell.search_aria }),
    );

    fireEvent.keyDown(window, { key: "/", metaKey: true });
    expect(
      screen.getByRole("dialog", { name: words.shortcuts.title }),
    ).toBeVisible();
  });

  it("applies a stored explicit theme to the document", async () => {
    window.localStorage.setItem("azdocs-theme", JSON.stringify("dark"));

    render(<App />);
    await loaded();

    expect(document.documentElement.dataset.theme).toBe("dark");
  });
});
