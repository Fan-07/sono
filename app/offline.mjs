// Runs a build tool with the setting that turns Sono into Sono Offline, the same way on
// Windows, Mac and Linux. Used by the "offline-..." scripts in package.json.
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const tools = { tauri: "@tauri-apps/cli/tauri.js", vite: "vite/bin/vite.js" };
const [tool, ...args] = process.argv.slice(2);
const script = fileURLToPath(new URL(`./node_modules/${tools[tool]}`, import.meta.url));

const run = spawnSync(process.execPath, [script, ...args], {
  stdio: "inherit",
  env: { ...process.env, TAURI_SONO_OFFLINE: "1" },
});
process.exit(run.status ?? 1);
