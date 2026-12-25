# The code editor is Monaco 0.52.2, vendored, without its language services

2026-12-25

The window has no bundler, no npm step and no network, so a library must be plain files loaded with `<script>`. Monaco 0.52.2 is the last release whose `min/vs` build is that; later ones expect a bundler. CodeMirror is smaller but comes only as modules that need bundling. We keep the editor, the syntax colors and the JSON checker (about 5 MB, 1 MB compressed in the exe) and leave out the TypeScript, CSS and HTML workers (7 MB more): next to a CLI, type checking belongs in the terminal, and half a project's errors would be false without its `node_modules` types. Upgrading past 0.52 means choosing again.
