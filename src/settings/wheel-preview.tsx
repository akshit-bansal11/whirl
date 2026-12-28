import type { CSSProperties } from "react";
import { iconFor } from "../lib/icons";
import type { SetDef } from "../lib/types";
import { C, HUB, HUE, pt, R, sectorPath } from "../wheel/geometry";
import { SLOT_INDICES } from "./config-helpers";

type WheelPreviewProps = {
  wheel: SetDef;
  title: string;
  selectedSlot: number;
};

const clip = (text: string, max: number) =>
  text.length > max ? `${text.slice(0, max - 1)}…` : text;

export function WheelPreview({ wheel, title, selectedSlot }: WheelPreviewProps) {
  const sectorWidth = 360 / 8;

  return (
    <div className="preview-frame">
      <svg className="wheel-preview-svg" viewBox="70 70 380 380" aria-hidden="true">
        <circle className="preview-disc" cx={C} cy={C} r={R} />
        {SLOT_INDICES.map((slotIndex) => {
          const slot = wheel.slots[slotIndex] ?? null;
          const a0 = (slotIndex - 0.5) * sectorWidth;
          const a1 = (slotIndex + 0.5) * sectorWidth;
          const path = sectorPath(HUB + 4, R, a0, a1, 1.5);
          const isSelected = slotIndex === selectedSlot;
          const style: CSSProperties & { "--h"?: string } = {
            "--h": HUE[slotIndex % HUE.length],
          };

          if (!slot) {
            return (
              <g
                key={`empty-${slotIndex}`}
                className={isSelected ? "preview-empty on" : "preview-empty"}
                style={style}
              >
                <path className="b" d={path.body} />
                <path className="r" d={path.rim} />
              </g>
            );
          }

          const [x, y] = pt((HUB + 4 + R) / 2 + R * 0.03, (a0 + a1) / 2);
          const Icon = iconFor(slot.icon);
          return (
            <g
              key={slot.id}
              className={isSelected ? "preview-sector on" : "preview-sector"}
              style={style}
            >
              <path className="b" d={path.body} />
              <path className="r" d={path.rim} />
              <Icon x={x - 10} y={y - 18} size={20} aria-hidden="true" />
              <text x={x} y={y + 16}>
                {slot.label}
              </text>
            </g>
          );
        })}
        <circle className="preview-rim" cx={C} cy={C} r={R} />
        <circle className="preview-hub" cx={C} cy={C} r={HUB} />
        <text className="preview-hub-title" x={C} y={C + 4}>
          {clip(title || "Whirl", 11)}
        </text>
      </svg>
    </div>
  );
}
