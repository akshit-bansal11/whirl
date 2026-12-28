import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import type { ViewItem, WheelModel } from "../lib/types";
import { Wheel } from "./wheel";

const bus = vi.hoisted(() => ({ model: (_: unknown) => {} }));

// Every command and listener becomes a no-op, except the one that delivers a model.
vi.mock("../lib/ipc", async (original) => {
  const names = Object.keys(await original<Record<string, unknown>>());
  const stop = () => {};
  return {
    ...Object.fromEntries(names.map((name) => [name, () => Promise.resolve(stop)])),
    onModel: (listener: (model: unknown) => void) => {
      bus.model = listener;
      return Promise.resolve(stop);
    },
  };
});

const item = (label: string, children: ViewItem[] | null = null): ViewItem => ({
  label,
  icon: "Folder",
  hold: false,
  lazy: false,
  children,
  defaultChild: null,
});

function open(slots: (ViewItem | null)[]) {
  const model: WheelModel = {
    session: 1,
    mode: "hotkey",
    title: "Whirl",
    waiting: false,
    sets: [{ id: "everyday", name: "Everyday", slots }],
    activeSet: 0,
    note: null,
  };
  act(() => bus.model(model));
}

const full = [item("Apps", [item("Notepad")]), ..."BCDEFGH".split("").map((name) => item(name))];
const active = () => screen.getByRole("menu").getAttribute("aria-activedescendant");

beforeEach(async () => {
  render(<Wheel />);
  await act(async () => {});
});
afterEach(cleanup);

test("a full set is one menu of eight items, and only ring parents have a popup", () => {
  open(full);
  expect(screen.getAllByRole("menu")).toHaveLength(1);
  const items = screen.getAllByRole("menuitem");
  expect(items).toHaveLength(8);
  expect(items.map((el) => el.getAttribute("aria-haspopup"))).toEqual([
    "menu",
    ...Array(7).fill(null),
  ]);
});

test("arrows move the active item and the live region follows", () => {
  open(full);
  const live = () => document.querySelector("[aria-live]")?.textContent;
  fireEvent.keyDown(window, { key: "ArrowRight" });
  const first = active();
  expect(document.getElementById(first ?? "")?.getAttribute("aria-label")).toBe(live());
  fireEvent.keyDown(window, { key: "ArrowRight" });
  expect(active()).not.toBe(first);
  expect(document.getElementById(active() ?? "")?.getAttribute("aria-label")).toBe(live());
});

test("an empty slot has no role", () => {
  open([item("Apps"), null, item("Run"), null]);
  expect(screen.getAllByRole("menuitem")).toHaveLength(2);
  const empty = document.querySelectorAll(".empty");
  expect(empty).toHaveLength(2);
  expect([...empty].map((el) => el.getAttribute("role"))).toEqual([null, null]);
});
