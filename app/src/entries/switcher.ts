import { mount } from "svelte";
import "../lib/base.css";
import Switcher from "../views/Switcher.svelte";

export default mount(Switcher, { target: document.getElementById("app")! });
