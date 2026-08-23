import { nodeResolve } from "@rollup/plugin-node-resolve";
import terser from "@rollup/plugin-terser";

export default {
  input: "frontend/editor.js",
  output: {
    file: "static/editor.js",
    format: "iife",
    sourcemap: true,
  },
  plugins: [nodeResolve(), terser()],
};
