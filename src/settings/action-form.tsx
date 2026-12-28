import { useId } from "react";
import type { AppEntry } from "../lib/settings-ipc";
import type { Action } from "../lib/types";
import {
  ACTION_OPTIONS,
  COMBO_ACTION_OPTIONS,
  CONVERT_SOURCES,
  defaultAction,
  findByValue,
  SLOT_INDICES,
  SYSTEM_COMMANDS,
  TEXT_OPS,
} from "./config-helpers";

type ActionFormProps = {
  action: Action;
  apps: AppEntry[];
  allowComplex: boolean;
  tagPrefix: string;
  onChange: (next: Action, tag: string | null) => void;
};

type AppOption = AppEntry & { key: string };

function withUniqueKeys(apps: AppEntry[]): AppOption[] {
  const counts = new Map<string, number>();
  return apps.map((app) => {
    const base = `${app.name}\0${app.target}`;
    const count = (counts.get(base) ?? 0) + 1;
    counts.set(base, count);
    return { ...app, key: `${base}\0${count}` };
  });
}

export function ActionForm({ action, apps, allowComplex, tagPrefix, onChange }: ActionFormProps) {
  const kindId = useId();
  const fieldId = useId();
  const appId = useId();
  const baseOptions = allowComplex ? ACTION_OPTIONS : COMBO_ACTION_OPTIONS;
  const kindOptions = baseOptions.some((opt) => opt.value === action.kind)
    ? baseOptions
    : ACTION_OPTIONS;

  function renderField() {
    switch (action.kind) {
      case "open": {
        const appOptions = withUniqueKeys(apps);
        const matchingApp = apps.some((item) => item.target === action.target)
          ? action.target
          : "";
        return (
          <>
            <div className="field-row">
              <label htmlFor={fieldId}>Target</label>
              <input
                id={fieldId}
                type="text"
                value={action.target}
                onChange={(e) =>
                  onChange({ kind: "open", target: e.target.value }, `${tagPrefix}:open-target`)
                }
              />
            </div>
            <div className="field-row">
              <label htmlFor={appId}>App</label>
              <select
                id={appId}
                value={matchingApp}
                onChange={(e) => {
                  const target = e.target.value;
                  if (target) onChange({ kind: "open", target }, null);
                }}
              >
                <option value="">Choose an app</option>
                {appOptions.map((item) => (
                  <option key={item.key} value={item.target}>
                    {item.name}
                  </option>
                ))}
              </select>
            </div>
          </>
        );
      }
      case "run":
        return (
          <div className="field-row">
            <label htmlFor={fieldId}>Command</label>
            <input
              id={fieldId}
              type="text"
              value={action.command}
              onChange={(e) =>
                onChange({ kind: "run", command: e.target.value }, `${tagPrefix}:run-command`)
              }
            />
          </div>
        );
      case "keys":
        return (
          <div className="field-row">
            <label htmlFor={fieldId}>Keys</label>
            <input
              id={fieldId}
              type="text"
              value={action.keys}
              onChange={(e) =>
                onChange({ kind: "keys", keys: e.target.value }, `${tagPrefix}:keys`)
              }
            />
          </div>
        );
      case "switch":
        return (
          <div className="field-row">
            <label htmlFor={fieldId}>Program</label>
            <input
              id={fieldId}
              type="text"
              value={action.exe}
              onChange={(e) =>
                onChange({ kind: "switch", exe: e.target.value }, `${tagPrefix}:switch-exe`)
              }
            />
          </div>
        );
      case "paste":
        return (
          <div className="field-row">
            <label htmlFor={fieldId}>Text</label>
            <textarea
              id={fieldId}
              rows={3}
              value={action.text}
              onChange={(e) =>
                onChange({ kind: "paste", text: e.target.value }, `${tagPrefix}:paste-text`)
              }
            />
          </div>
        );
      case "system":
        return (
          <div className="field-row">
            <label htmlFor={fieldId}>System command</label>
            <select
              id={fieldId}
              value={action.command}
              onChange={(e) => {
                const command = findByValue(SYSTEM_COMMANDS, e.target.value);
                if (command) onChange({ kind: "system", command }, null);
              }}
            >
              {SYSTEM_COMMANDS.map((item) => (
                <option key={item.value} value={item.value}>
                  {item.label}
                </option>
              ))}
            </select>
          </div>
        );
      case "text":
        return (
          <div className="field-row">
            <label htmlFor={fieldId}>Operation</label>
            <select
              id={fieldId}
              value={action.op}
              onChange={(e) => {
                const op = findByValue(TEXT_OPS, e.target.value);
                if (op) onChange({ kind: "text", op }, null);
              }}
            >
              {TEXT_OPS.map((item) => (
                <option key={item.value} value={item.value}>
                  {item.label}
                </option>
              ))}
            </select>
          </div>
        );
      case "convert":
        return (
          <div className="field-row">
            <label htmlFor={fieldId}>Source</label>
            <select
              id={fieldId}
              value={action.source}
              onChange={(e) => {
                const source = findByValue(CONVERT_SOURCES, e.target.value);
                if (source) onChange({ kind: "convert", source }, null);
              }}
            >
              {CONVERT_SOURCES.map((item) => (
                <option key={item.value} value={item.value}>
                  {item.label}
                </option>
              ))}
            </select>
          </div>
        );
      case "snip":
        return null;
      case "combo": {
        const steps = action.steps;
        const updateStep = (stepIndex: number, nextStep: Action, tag: string | null) => {
          const nextSteps = steps.map((existing, idx) => (idx === stepIndex ? nextStep : existing));
          onChange({ kind: "combo", steps: nextSteps }, tag);
        };
        const swapSteps = (from: number, to: number) => {
          const fromStep = steps[from];
          const toStep = steps[to];
          if (!fromStep || !toStep) return;
          const nextSteps = steps.map((existing, idx) => {
            if (idx === from) return toStep;
            if (idx === to) return fromStep;
            return existing;
          });
          onChange({ kind: "combo", steps: nextSteps }, null);
        };
        const removeStep = (stepIndex: number) => {
          if (steps.length <= 2) return;
          const nextSteps = steps.filter((_, idx) => idx !== stepIndex);
          onChange({ kind: "combo", steps: nextSteps }, null);
        };
        const addStep = () => {
          if (steps.length >= 8) return;
          onChange({ kind: "combo", steps: [...steps, { kind: "open", target: "" }] }, null);
        };

        return (
          <div className="combo-section">
            <ol aria-label="Combo steps" className="nested-list">
              {SLOT_INDICES.slice(0, steps.length).map((stepIndex) => {
                const step = steps[stepIndex];
                if (!step) return null;
                const stepNumber = stepIndex + 1;
                return (
                  <li key={`step-${stepIndex}`} className="nested-card">
                    <div className="nested-header">
                      <span className="nested-title">{`Step ${stepNumber}`}</span>
                      <div className="nested-actions">
                        <button
                          type="button"
                          aria-label={`Move step ${stepNumber} up`}
                          disabled={stepIndex === 0}
                          onClick={() => swapSteps(stepIndex, stepIndex - 1)}
                        >
                          Up
                        </button>
                        <button
                          type="button"
                          aria-label={`Move step ${stepNumber} down`}
                          disabled={stepIndex === steps.length - 1}
                          onClick={() => swapSteps(stepIndex, stepIndex + 1)}
                        >
                          Down
                        </button>
                        <button
                          type="button"
                          aria-label={`Remove step ${stepNumber}`}
                          disabled={steps.length <= 2}
                          onClick={() => removeStep(stepIndex)}
                        >
                          Remove
                        </button>
                      </div>
                    </div>
                    <ActionForm
                      action={step}
                      apps={apps}
                      allowComplex={false}
                      tagPrefix={`${tagPrefix}:step-${stepIndex}`}
                      onChange={(nextStep, tag) => updateStep(stepIndex, nextStep, tag)}
                    />
                  </li>
                );
              })}
            </ol>
            <button type="button" disabled={steps.length >= 8} onClick={addStep}>
              Add step
            </button>
          </div>
        );
      }
    }
  }

  return (
    <div className="action-form">
      <div className="field-row">
        <label htmlFor={kindId}>Action</label>
        <select
          id={kindId}
          value={action.kind}
          onChange={(e) => {
            const nextKind = findByValue(ACTION_OPTIONS, e.target.value);
            if (nextKind && nextKind !== action.kind) {
              onChange(defaultAction(nextKind), null);
            }
          }}
        >
          {kindOptions.map((item) => (
            <option key={item.value} value={item.value}>
              {item.label}
            </option>
          ))}
        </select>
      </div>
      {renderField()}
    </div>
  );
}
