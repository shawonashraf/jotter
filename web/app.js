const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const editor = document.getElementById("editor");
const preview = document.getElementById("preview");
const status = document.getElementById("status");
let currentPath = null;
let dirty = false;
let previewTimer = null;

function setStatus(text) {
  status.textContent = text;
}

function schedulePreview() {
  if (previewTimer !== null) {
    clearTimeout(previewTimer);
  }
  previewTimer = setTimeout(refreshPreview, 200);
}

async function refreshPreview() {
  try {
    const html = await invoke("render_preview", { text: editor.value });
    preview.srcdoc = html;
  } catch (error) {
    setStatus(`Preview error: ${error}`);
  }
}

async function openDialog() {
  try {
    const result = await invoke("open_dialog");
    if (!result) return;
    editor.value = result.contents;
    currentPath = result.path;
    dirty = false;
    setStatus(currentPath);
    await refreshPreview();
  } catch (error) {
    setStatus(`Open failed: ${error}`);
  }
}

async function save() {
  try {
    const result = await invoke("save_current", { text: editor.value });
    currentPath = result.path;
    dirty = false;
    setStatus(`Saved ${currentPath}`);
  } catch (error) {
    setStatus(`Save failed: ${error}`);
  }
}

async function saveAs() {
  try {
    const result = await invoke("save_as_dialog", { text: editor.value });
    if (!result) return;
    currentPath = result.path;
    dirty = false;
    setStatus(`Saved ${currentPath}`);
  } catch (error) {
    setStatus(`Save failed: ${error}`);
  }
}

async function exportHtml(styled) {
  try {
    const result = await invoke("export_dialog", {
      text: editor.value,
      styled,
    });
    if (result) {
      setStatus(`Exported ${result.path}`);
    }
  } catch (error) {
    setStatus(`Export failed: ${error}`);
  }
}

document.getElementById("open").addEventListener("click", openDialog);
document.getElementById("save").addEventListener("click", save);
document.getElementById("save-as").addEventListener("click", saveAs);
document.getElementById("export").addEventListener("click", () => exportHtml(true));
document.getElementById("toggle-preview").addEventListener("click", () => {
  document.body.classList.toggle("preview-hidden");
});

editor.addEventListener("input", () => {
  dirty = true;
  setStatus(currentPath ? `${currentPath} (edited)` : "Untitled (edited)");
  schedulePreview();
});

listen("menu-open", openDialog);
listen("menu-save", save);
listen("menu-save-as", saveAs);
listen("menu-export", (event) => exportHtml(event.payload === true));
listen("menu-toggle-preview", () => {
  document.body.classList.toggle("preview-hidden");
});
listen("menu-reload-preview", refreshPreview);
listen("theme-changed", refreshPreview);

refreshPreview();