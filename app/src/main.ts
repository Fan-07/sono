import { mount } from "svelte";
import "./app.css";
import App from "./App.svelte";
import { mac } from "./lib/platform";

// the Mac window has no title bar: the interface makes room for the window buttons itself
if (mac) document.documentElement.classList.add("mac");

const app = mount(App, { target: document.getElementById("app")! });
export default app;
