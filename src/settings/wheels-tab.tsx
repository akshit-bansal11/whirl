import { ArrowDown, ArrowUp } from "lucide-react";
import { type CSSProperties, useEffect, useId, useRef, useState } from "react";
import { ICON_NAMES, iconFor } from "../lib/icons";
import type { AppEntry } from "../lib/settings-ipc";
import type { Action, Child, Config, Slot } from "../lib/types";
import { HUE } from "../wheel/geometry";
import { ActionForm } from "./action-form";
import {
  canRemoveWheel,
  findByValue,
  findWheel,
  iconLabel,
  isAppWheel,
  renameWheelInConfig,
  SLOT_INDICES,
  SLOT_TYPE_OPTIONS,
  slotTypeOf,
  wheelDisplayName,
} from "./config-helpers";
import {
  addAppWheel,
  addChild,
  addSet,
  type Change,
  moveChild,
  moveSlot,
  newId,
  removeAppWheel,
  removeChild,
  removeSet,
  removeSlot,
  setSlot,
} from "./editor-state";
import { WheelPreview } from "./wheel-preview";

type WheelsTabProps = {
  config: Config;
  apps: AppEntry[];
  selectedWheelId: string;
  selectedSlot: number;
  onSelectWheel: (id: string) => void;
  onSelectSlot: (index: number) => void;
  onApply: (change: Change, tag?: string | null) => Config;
};

type IconSelectProps = {
  id: string;
  value: string;
  onChange: (icon: string) => void;
};

function IconSelect({ id, value, onChange }: IconSelectProps) {
  const options = ICON_NAMES.includes(value) ? ICON_NAMES : [value, ...ICON_NAMES];
  const PreviewIcon = iconFor(value);
  return (
    <div className="icon-select-wrap">
      <PreviewIcon size={18} className="icon-preview" aria-hidden="true" />
      <select id={id} value={value} onChange={(e) => onChange(e.target.value)}>
        {options.map((iconName) => (
          <option key={iconName} value={iconName}>
            {iconLabel(iconName)}
          </option>
        ))}
      </select>
    </div>
  );
}

type RingChildEditorProps = {
  child: Child;
  childIndex: number;
  total: number;
  wheelId: string;
  slotIndex: number;
  apps: AppEntry[];
  onApply: (change: Change, tag?: string | null) => Config;
  onUpdateChild: (updater: (child: Child) => Child, tag?: string | null) => void;
};

function RingChildEditor({
  child,
  childIndex,
  total,
  wheelId,
  slotIndex,
  apps,
  onApply,
  onUpdateChild,
}: RingChildEditorProps) {
  const labelId = useId();
  const iconId = useId();
  const childName = child.label.trim() || `item ${childIndex + 1}`;

  return (
    <li className="nested-card">
      <div className="nested-header">
        <span className="nested-title">{childName}</span>
        <div className="nested-actions">
          <button
            type="button"
            aria-label={`Move ${childName} up`}
            disabled={childIndex === 0}
            onClick={() => onApply(moveChild(wheelId, slotIndex, childIndex, childIndex - 1))}
          >
            Up
          </button>
          <button
            type="button"
            aria-label={`Move ${childName} down`}
            disabled={childIndex === total - 1}
            onClick={() => onApply(moveChild(wheelId, slotIndex, childIndex, childIndex + 1))}
          >
            Down
          </button>
          <button
            type="button"
            aria-label={`Remove ${childName}`}
            disabled={total <= 1}
            onClick={() => onApply(removeChild(wheelId, slotIndex, childIndex))}
          >
            Remove
          </button>
        </div>
      </div>
      <div className="field-row">
        <label htmlFor={labelId}>Label</label>
        <input
          id={labelId}
          type="text"
          maxLength={10}
          value={child.label}
          onChange={(e) =>
            onUpdateChild(
              (current) => ({ ...current, label: e.target.value }),
              `child-label:${wheelId}:${slotIndex}:${child.id}`,
            )
          }
        />
      </div>
      <div className="field-row">
        <label htmlFor={iconId}>Icon</label>
        <IconSelect
          id={iconId}
          value={child.icon}
          onChange={(icon) => onUpdateChild((current) => ({ ...current, icon }), null)}
        />
      </div>
      <ActionForm
        action={child.action}
        apps={apps}
        allowComplex={true}
        tagPrefix={`child-${wheelId}-${slotIndex}-${child.id}`}
        onChange={(nextAction, tag) =>
          onUpdateChild((current) => ({ ...current, action: nextAction }), tag)
        }
      />
    </li>
  );
}

export function WheelsTab({
  config,
  apps,
  selectedWheelId,
  selectedSlot,
  onSelectWheel,
  onSelectSlot,
  onApply,
}: WheelsTabProps) {
  const wheelSelectId = useId();
  const wheelNameId = useId();
  const appExeId = useId();
  const slotTypeId = useId();
  const slotLabelId = useId();
  const slotIconId = useId();

  const [exeInput, setExeInput] = useState("");
  const [dragIndex, setDragIndex] = useState<number | null>(null);
  const moveUpRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const moveDownRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const pendingFocus = useRef<{ wheelId: string; index: number; control: "up" | "down" } | null>(
    null,
  );

  const wheel = findWheel(config, selectedWheelId) ?? config.sets[0] ?? config.text;
  const currentSlot = wheel.slots[selectedSlot] ?? null;
  const currentType = slotTypeOf(currentSlot);
  const slotAction =
    currentSlot && typeof currentSlot.body !== "string" && "action" in currentSlot.body
      ? currentSlot.body.action
      : null;
  const slotRing =
    currentSlot && typeof currentSlot.body !== "string" && "ring" in currentSlot.body
      ? currentSlot.body.ring
      : null;
  const displayTitle = wheelDisplayName(config, wheel.id);

  useEffect(() => {
    const pending = pendingFocus.current;
    if (!pending || pending.wheelId !== wheel.id) return;
    pendingFocus.current = null;
    const target =
      pending.control === "up"
        ? moveUpRefs.current[pending.index]
        : moveDownRefs.current[pending.index];
    target?.focus();
  });

  const normalizedExe = exeInput.trim().toLowerCase();
  const canAddApp =
    normalizedExe.length > 4 &&
    normalizedExe.endsWith(".exe") &&
    config.apps.length < 32 &&
    !config.apps.some((item) => item.exe.toLowerCase() === normalizedExe);

  function handleAddSet() {
    const before = new Set(config.sets.map((item) => item.id));
    const next = onApply(addSet());
    const added = next.sets.find((item) => !before.has(item.id));
    if (added) onSelectWheel(added.id);
  }

  function handleRemoveWheel() {
    const change = isAppWheel(config, wheel.id) ? removeAppWheel(wheel.id) : removeSet(wheel.id);
    onApply(change);
  }

  function handleAddAppWheel() {
    if (!canAddApp) return;
    const before = new Set(config.apps.map((item) => item.set.id));
    const next = onApply(addAppWheel(normalizedExe));
    const added = next.apps.find((item) => !before.has(item.set.id));
    if (added) {
      onSelectWheel(added.set.id);
      setExeInput("");
    }
  }

  function handleMoveSlot(from: number, to: number, dir: "up" | "down") {
    onApply(moveSlot(wheel.id, from, to));
    if (selectedSlot === from) onSelectSlot(to);
    else if (selectedSlot === to) onSelectSlot(from);
    const canRepeat = dir === "up" ? to > 0 : to < 7;
    const control = canRepeat ? dir : dir === "up" ? "down" : "up";
    pendingFocus.current = { wheelId: wheel.id, index: to, control };
  }

  function updateCurrentSlot(updater: (slot: Slot) => Slot, tag: string | null = null) {
    if (!currentSlot) return;
    onApply(setSlot(wheel.id, selectedSlot, updater(currentSlot)), tag);
  }

  function handleSlotTypeChange(nextRaw: string) {
    const nextType = findByValue(SLOT_TYPE_OPTIONS, nextRaw);
    if (!nextType || nextType === currentType) return;

    if (nextType === "empty") {
      onApply(removeSlot(wheel.id, selectedSlot));
      return;
    }

    const baseId = currentSlot?.id ?? newId();
    const baseLabel = currentSlot?.label ?? "New";
    const baseIcon = currentSlot?.icon ?? "Circle";

    if (nextType === "action") {
      onApply(
        setSlot(wheel.id, selectedSlot, {
          id: baseId,
          label: baseLabel,
          icon: baseIcon,
          body: { action: { kind: "open", target: "" } },
        }),
      );
      return;
    }

    if (nextType === "ring") {
      const inheritedAction: Action =
        currentSlot && typeof currentSlot.body !== "string" && "action" in currentSlot.body
          ? currentSlot.body.action
          : { kind: "open", target: "" };
      onApply(
        setSlot(wheel.id, selectedSlot, {
          id: baseId,
          label: baseLabel,
          icon: baseIcon,
          body: {
            ring: [
              {
                id: newId(),
                label: "Item",
                icon: "Circle",
                action: inheritedAction,
              },
            ],
          },
        }),
      );
      return;
    }

    onApply(
      setSlot(wheel.id, selectedSlot, {
        id: baseId,
        label: baseLabel,
        icon: baseIcon,
        body: "openWindows",
      }),
    );
  }

  function updateRingChild(
    childIndex: number,
    updater: (child: Child) => Child,
    tag: string | null = null,
  ) {
    updateCurrentSlot((slot) => {
      if (typeof slot.body === "string" || !("ring" in slot.body)) return slot;
      const ring = slot.body.ring.map((existing, idx) =>
        idx === childIndex ? updater(existing) : existing,
      );
      return { ...slot, body: { ring } };
    }, tag);
  }

  return (
    <div className="wheels-layout">
      <div className="wheel-toolbar">
        <div className="toolbar-group">
          <label htmlFor={wheelSelectId}>Wheel</label>
          <select
            id={wheelSelectId}
            value={wheel.id}
            onChange={(e) => onSelectWheel(e.target.value)}
          >
            <optgroup label="Sets">
              {config.sets.map((item) => (
                <option key={item.id} value={item.id}>
                  {item.name || "Untitled set"}
                </option>
              ))}
            </optgroup>
            <optgroup label="Selection">
              <option value={config.text.id}>Selected text</option>
            </optgroup>
            {config.apps.length > 0 && (
              <optgroup label="App wheels">
                {config.apps.map((item) => (
                  <option key={item.set.id} value={item.set.id}>
                    {item.exe}
                  </option>
                ))}
              </optgroup>
            )}
          </select>
        </div>

        <div className="toolbar-group">
          <label htmlFor={wheelNameId}>Wheel name</label>
          <input
            id={wheelNameId}
            type="text"
            value={wheel.name}
            onChange={(e) => {
              const name = e.target.value;
              onApply(
                (currentConfig) => renameWheelInConfig(currentConfig, wheel.id, name),
                `wheel-name:${wheel.id}`,
              );
            }}
          />
        </div>

        <div className="toolbar-actions">
          <button type="button" disabled={config.sets.length >= 8} onClick={handleAddSet}>
            Add set
          </button>
          <button
            type="button"
            disabled={!canRemoveWheel(config, wheel.id)}
            onClick={handleRemoveWheel}
          >
            Remove wheel
          </button>
        </div>

        <div className="toolbar-group">
          <label htmlFor={appExeId}>App</label>
          <input
            id={appExeId}
            type="text"
            placeholder="notepad.exe"
            aria-describedby={`${appExeId}-hint`}
            value={exeInput}
            onChange={(e) => setExeInput(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && canAddApp) {
                e.preventDefault();
                handleAddAppWheel();
              }
            }}
          />
          <button type="button" disabled={!canAddApp} onClick={handleAddAppWheel}>
            Add app wheel
          </button>
          <p className="hint" id={`${appExeId}-hint`}>
            Program name, for example notepad.exe
          </p>
        </div>
      </div>

      <div className="wheels-columns">
        <div className="column column-slots">
          <ol aria-label="Slots" className="slot-list">
            {SLOT_INDICES.map((slotIndex) => {
              const slot = wheel.slots[slotIndex] ?? null;
              const slotNum = slotIndex + 1;
              const labelText = slot ? `${slotNum}. ${slot.label}` : `${slotNum}. Empty`;
              const moveTarget = slot ? slot.label || `slot ${slotNum}` : `slot ${slotNum}`;
              const SlotIcon = slot ? iconFor(slot.icon) : null;
              const isSelected = selectedSlot === slotIndex;
              const rowStyle: CSSProperties & { "--h"?: string } = {
                "--h": HUE[slotIndex % HUE.length],
              };

              return (
                <li
                  key={slot ? slot.id : `empty-${slotIndex}`}
                  className={isSelected ? "slot-row selected" : "slot-row"}
                  style={rowStyle}
                  draggable={true}
                  onDragStart={(e) => {
                    setDragIndex(slotIndex);
                    if (e.dataTransfer) {
                      e.dataTransfer.effectAllowed = "move";
                      e.dataTransfer.setData("text/plain", String(slotIndex));
                    }
                  }}
                  onDragOver={(e) => {
                    e.preventDefault();
                    if (e.dataTransfer) e.dataTransfer.dropEffect = "move";
                  }}
                  onDrop={(e) => {
                    e.preventDefault();
                    const raw = e.dataTransfer ? e.dataTransfer.getData("text/plain") : "";
                    const parsed = raw !== "" ? Number(raw) : -1;
                    const from = dragIndex ?? (Number.isInteger(parsed) ? parsed : -1);
                    setDragIndex(null);
                    if (from >= 0 && from < 8 && from !== slotIndex) {
                      onApply(moveSlot(wheel.id, from, slotIndex));
                      if (selectedSlot === from) onSelectSlot(slotIndex);
                      else if (selectedSlot === slotIndex) onSelectSlot(from);
                    }
                  }}
                  onDragEnd={() => setDragIndex(null)}
                >
                  <button
                    type="button"
                    className="slot-btn"
                    aria-pressed={isSelected}
                    onClick={() => onSelectSlot(slotIndex)}
                  >
                    {SlotIcon && <SlotIcon size={16} className="slot-icon" aria-hidden="true" />}
                    <span className="slot-label">{labelText}</span>
                  </button>
                  <div className="slot-moves">
                    <button
                      ref={(el) => {
                        moveUpRefs.current[slotIndex] = el;
                      }}
                      type="button"
                      className="move-btn"
                      aria-label={`Move ${moveTarget} up`}
                      disabled={slotIndex === 0}
                      onClick={() => handleMoveSlot(slotIndex, slotIndex - 1, "up")}
                    >
                      <ArrowUp size={14} aria-hidden="true" />
                    </button>
                    <button
                      ref={(el) => {
                        moveDownRefs.current[slotIndex] = el;
                      }}
                      type="button"
                      className="move-btn"
                      aria-label={`Move ${moveTarget} down`}
                      disabled={slotIndex === 7}
                      onClick={() => handleMoveSlot(slotIndex, slotIndex + 1, "down")}
                    >
                      <ArrowDown size={14} aria-hidden="true" />
                    </button>
                  </div>
                </li>
              );
            })}
          </ol>
        </div>

        <div className="column column-editor">
          <fieldset className="slot-fieldset">
            <legend>{`Slot ${selectedSlot + 1}`}</legend>
            <div className="field-row">
              <label htmlFor={slotTypeId}>Type</label>
              <select
                id={slotTypeId}
                value={currentType}
                onChange={(e) => handleSlotTypeChange(e.target.value)}
              >
                {SLOT_TYPE_OPTIONS.map((item) => (
                  <option key={item.value} value={item.value}>
                    {item.label}
                  </option>
                ))}
              </select>
            </div>

            {currentSlot !== null && (
              <>
                <div className="field-row">
                  <label htmlFor={slotLabelId}>Label</label>
                  <input
                    id={slotLabelId}
                    type="text"
                    maxLength={10}
                    value={currentSlot.label}
                    onChange={(e) =>
                      updateCurrentSlot(
                        (slot) => ({ ...slot, label: e.target.value }),
                        `slot-label:${wheel.id}:${selectedSlot}`,
                      )
                    }
                  />
                </div>
                <div className="field-row">
                  <label htmlFor={slotIconId}>Icon</label>
                  <IconSelect
                    id={slotIconId}
                    value={currentSlot.icon}
                    onChange={(icon) => updateCurrentSlot((slot) => ({ ...slot, icon }))}
                  />
                </div>

                {slotAction && (
                  <ActionForm
                    action={slotAction}
                    apps={apps}
                    allowComplex={true}
                    tagPrefix={`slot-${wheel.id}-${selectedSlot}`}
                    onChange={(action, tag) =>
                      updateCurrentSlot((slot) => ({ ...slot, body: { action } }), tag)
                    }
                  />
                )}

                {slotRing && (
                  <div className="ring-section">
                    <ol aria-label="Ring items" className="nested-list">
                      {slotRing.map((child, childIndex) => (
                        <RingChildEditor
                          key={child.id}
                          child={child}
                          childIndex={childIndex}
                          total={slotRing.length}
                          wheelId={wheel.id}
                          slotIndex={selectedSlot}
                          apps={apps}
                          onApply={onApply}
                          onUpdateChild={(updater, tag) =>
                            updateRingChild(childIndex, updater, tag)
                          }
                        />
                      ))}
                    </ol>
                    <button
                      type="button"
                      disabled={slotRing.length >= 8}
                      onClick={() => onApply(addChild(wheel.id, selectedSlot))}
                    >
                      Add item
                    </button>
                  </div>
                )}

                {currentSlot.body === "openWindows" && (
                  <p className="hint">Lists open application windows when activated.</p>
                )}
              </>
            )}
          </fieldset>
        </div>

        <div className="column column-preview">
          <WheelPreview wheel={wheel} title={displayTitle} selectedSlot={selectedSlot} />
        </div>
      </div>
    </div>
  );
}
