// Unsaved-changes confirmation dialog shown on `close-requested` (window close or `File -> Exit`).

import { createSignal, onCleanup, onMount } from "solid-js";
import { type Backend, report } from "../ipc";
import { setUi, ui } from "./store";

export interface CloseHandlers {
  onCloseRequested(): void;
  confirmIfDirty(onProceed: () => Promise<void>): void;
  requestNewDocument(onProceed: () => Promise<void>): void;
  handleSave(): Promise<void>;
  handleDiscard(): Promise<void>;
  handleCancel(): Promise<void>;
}

/**
 * Coordinates `close-requested` and dirty in-window navigation (`File -> New`,
 * opening another file from the sidebar) with a re-entrancy guard so duplicate
 * events cannot stack dialogs and a failed or cancelled save never discards
 * unsaved work.
 */
export function createCloseHandlers(
  backend: Backend,
  save: () => Promise<void>,
  isDirty: () => boolean,
): CloseHandlers {
  let promptOpen = false;
  let pendingAction: (() => Promise<void>) | null = null;

  const finish = () => {
    setUi("closeDialog", false);
    promptOpen = false;
    pendingAction = null;
  };

  const confirmIfDirty = (onProceed: () => Promise<void>) => {
    if (!isDirty()) {
      void onProceed().catch(report);
      return;
    }
    if (promptOpen || ui.closeDialog) return;
    pendingAction = onProceed;
    promptOpen = true;
    setUi("closeDialog", true);
  };

  return {
    onCloseRequested() {
      if (promptOpen || ui.closeDialog) return;
      pendingAction = null;
      promptOpen = true;
      setUi("closeDialog", true);
    },
    confirmIfDirty,
    requestNewDocument: confirmIfDirty,
    async handleSave() {
      const nextAction = pendingAction;
      try {
        try {
          await save();
        } catch (err) {
          report(err);
        }
        if (nextAction) {
          if (!isDirty()) {
            await nextAction();
          }
        } else if (!isDirty()) {
          await backend.confirmClose();
        } else {
          await backend.cancelClose();
        }
      } finally {
        finish();
      }
    },
    async handleDiscard() {
      const nextAction = pendingAction;
      try {
        if (nextAction) {
          await nextAction();
        } else {
          await backend.confirmClose();
        }
      } finally {
        finish();
      }
    },
    async handleCancel() {
      const nextAction = pendingAction;
      try {
        if (!nextAction) {
          await backend.cancelClose();
        }
      } finally {
        finish();
      }
    },
  };
}

export function CloseDialog(props: {
  onSave(): void | Promise<void>;
  onDiscard(): void | Promise<void>;
  onCancel(): void | Promise<void>;
}) {
  let saveBtn!: HTMLButtonElement;
  const [busy, setBusy] = createSignal(false);

  const run = (action: () => void | Promise<void>) => {
    if (busy()) return;
    setBusy(true);
    void Promise.resolve(action()).finally(() => setBusy(false));
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape" && !busy()) {
      e.preventDefault();
      e.stopPropagation();
      run(props.onCancel);
    }
  };

  onMount(() => {
    window.addEventListener("keydown", onKeyDown, true);
    requestAnimationFrame(() => saveBtn?.focus());
  });
  onCleanup(() => {
    window.removeEventListener("keydown", onKeyDown, true);
  });

  return (
    <>
      <div class="modal-backdrop in" onMouseDown={() => run(props.onCancel)} />
      <div
        class="modal in"
        id="close-confirm-dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="close-confirm-title"
        aria-describedby="close-confirm-desc"
        style={{ display: "block" }}
        onMouseDown={(e) => e.target === e.currentTarget && run(props.onCancel)}
      >
        <div class="modal-dialog">
          <div class="modal-content">
            <div class="modal-header">
              <div class="modal-title" id="close-confirm-title">
                Unsaved Changes
              </div>
            </div>
            <div class="modal-body" id="close-confirm-desc">
              Do you want to save the changes made to {ui.path ? `"${ui.path}"` : "this document"}?
            </div>
            <div class="modal-footer">
              <button
                type="button"
                id="close-cancel-btn"
                class="btn btn-default"
                disabled={busy()}
                onClick={() => run(props.onCancel)}
              >
                Cancel
              </button>
              <button
                type="button"
                id="close-discard-btn"
                class="btn btn-default"
                disabled={busy()}
                onClick={() => run(props.onDiscard)}
              >
                Don't Save
              </button>
              <button
                ref={saveBtn}
                type="button"
                id="close-save-btn"
                class="btn btn-primary"
                disabled={busy()}
                onClick={() => run(props.onSave)}
              >
                Save
              </button>
            </div>
          </div>
        </div>
      </div>
    </>
  );
}
