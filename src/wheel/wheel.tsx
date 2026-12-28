import { useEffect, useState } from "react";
import { closeWheel, onClosed, onModel, painted, wheelMounted } from "../lib/ipc";
import type { WheelModel } from "../lib/types";
import { C, HUB, R, SIZE, sectorPath } from "./geometry";

const HUES = [
  "#f2b632",
  "#35c3cf",
  "#a98af5",
  "#7ac83c",
  "#2fbf9a",
  "#f0883c",
  "#f4655d",
  "#8b8df6",
];
const SECTORS = HUES.map((hue, i) => ({
  hue,
  ...sectorPath(HUB + 4, R, (i - 0.5) * 45, (i + 0.5) * 45, 1.5),
}));
const GROOVES = [1, 2, 3, 4, 5, 6, 7, 8].map((i) => HUB + ((R - HUB) * i) / 9);

export function Wheel() {
  const [model, setModel] = useState<WheelModel | null>(null);

  useEffect(() => {
    const listeners = [onModel(setModel), onClosed(() => setModel(null))];
    Promise.all(listeners).then(wheelMounted);
    return () => {
      for (const listener of listeners) {
        listener.then((unlisten) => unlisten());
      }
    };
  }, []);

  useEffect(() => {
    if (!model) {
      return;
    }
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        closeWheel(model.session);
      }
    };
    window.addEventListener("keydown", onKey);
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(() => painted(model.session));
    });
    return () => {
      window.removeEventListener("keydown", onKey);
      cancelAnimationFrame(frame);
    };
  }, [model]);

  if (!model) {
    return null;
  }
  return (
    <svg
      key={model.session}
      className="wheel"
      viewBox={`0 0 ${SIZE} ${SIZE}`}
      role="img"
      aria-label={model.title}
    >
      <circle className="disc" cx={C} cy={C} r={R} />
      {SECTORS.map((sector) => (
        <g key={sector.hue}>
          <path className="disc" d={sector.body} />
          <path className="sector-rim" d={sector.rim} stroke={sector.hue} />
        </g>
      ))}
      {GROOVES.map((radius) => (
        <circle key={radius} className="groove" cx={C} cy={C} r={radius} />
      ))}
      <circle className="rim" cx={C} cy={C} r={R} />
      <circle className="hub" cx={C} cy={C} r={HUB} />
      <text className="title" x={C} y={C}>
        {model.title}
      </text>
    </svg>
  );
}
