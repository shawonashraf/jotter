const { invoke } = window.__TAURI__.core;

invoke("app_info").then((info) => {
  document.getElementById("version").textContent = `Version ${info.version}`;
});