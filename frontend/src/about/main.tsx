// About window entry point.

import "../styles/preferences.css";
import { render } from "solid-js/web";
import { connect, report } from "../ipc";
import { About } from "./About";

async function start() {
  const backend = await connect();
  const info = await backend.appInfo().catch(() => ({
    name: "Jotter",
    version: "0.1.0",
  }));
  render(() => <About info={info} />, document.body);
}

void start().catch(report);
