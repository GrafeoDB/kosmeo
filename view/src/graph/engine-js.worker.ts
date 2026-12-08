// kosmeo's plain-JS build in a worker, for a page that refuses WebAssembly: the same bytes, about twice as slow
import init, { Layout, Options } from "kosmeo/js";
import { serve } from "./engine-run.js";

serve(init, Layout as never, Options as never, "js");
