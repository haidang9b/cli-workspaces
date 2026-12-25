Vendored from npm (MIT license, see LICENSE):

- monaco-editor 0.52.2: `vs/` is the package's `min/vs`, an AMD build that
  `loader.js` loads as plain files. No bundler.

Left out on purpose (see specs/decisions/vendored-editor.md): the workers for
TypeScript, CSS and HTML, the translations (`nls.messages.*.js`) and the source
maps. `codeview.js` switches those languages' services off, so the workers are
never asked for. The small `*Mode.js` files stay: Monaco loads them together
with the colors.

To update, `npm pack monaco-editor@<version>` and copy the same files.
