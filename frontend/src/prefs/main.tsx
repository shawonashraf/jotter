// Preferences window entry point.
//
// Adapted from Marpora (`web/src/prefs/main.tsx`, commit
// `0c33b171d59484fd9e15a36aabf391772c3cdcd0`), Copyright 2026 Mohammad Askari,
// licensed under the Apache License, Version 2.0.

import "../styles/preferences.css";
import { render } from "solid-js/web";
import { connect, report } from "../ipc";
import { Preferences } from "./Preferences";

async function start() {
  const backend = await connect();
  const [settings, themes] = await Promise.all([backend.getSettings(), backend.listThemes().catch(() => [])]);
  render(() => <Preferences backend={backend} settings={settings} themes={themes} />, document.body);
}

void start().catch(report);
