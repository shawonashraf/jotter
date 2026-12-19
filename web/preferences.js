const { invoke } = window.__TAURI__.core;

const list = document.getElementById("themes");
const status = document.getElementById("status");
const dirLabel = document.getElementById("themes-dir");

function renderThemes(themes) {
  list.textContent = "";
  if (!themes.length) {
    const item = document.createElement("li");
    item.textContent = "No themes found. Choose a Themes folder.";
    list.appendChild(item);
    return;
  }
  for (const theme of themes) {
    const item = document.createElement("li");
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = theme.has_user_css ? `${theme.name} (user CSS)` : theme.name;
    button.addEventListener("click", async () => {
      try {
        const applied = await invoke("set_theme", { name: theme.name });
        status.textContent = `Applied ${applied.name}`;
      } catch (error) {
        status.textContent = `Theme error: ${error}`;
      }
    });
    item.appendChild(button);
    list.appendChild(item);
  }
}

async function refresh() {
  const themes = await invoke("list_themes");
  renderThemes(themes);
}

document.getElementById("choose-themes").addEventListener("click", async () => {
  try {
    const themes = await invoke("choose_themes_dir");
    if (themes) {
      renderThemes(themes);
      status.textContent = "Themes folder updated";
    }
  } catch (error) {
    status.textContent = `Folder error: ${error}`;
  }
});

refresh();