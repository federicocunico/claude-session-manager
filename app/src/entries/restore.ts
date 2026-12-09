import { mount } from "svelte";
import "../lib/base.css";
import Restore from "../views/Restore.svelte";

export default mount(Restore, { target: document.getElementById("app")! });
