import { mount } from "svelte";
import "../lib/base.css";
import Main from "../views/Main.svelte";

export default mount(Main, { target: document.getElementById("app")! });
