Vendored from npm (MIT license, see LICENSE; the addons share it):

- @xterm/xterm 6.0.0: xterm.js, xterm.css
- @xterm/addon-fit 0.11.0: addon-fit.js
- @xterm/addon-webgl 0.19.0: addon-webgl.js
- @xterm/addon-unicode11 0.9.0: addon-unicode11.js
- @xterm/addon-search 0.16.0: addon-search.js, released together with xterm.js
  6.0.0. From
  https://registry.npmjs.org/@xterm/addon-search/-/addon-search-0.16.0.tgz,
  unchanged. SHA-256:
  `7bc1b8c7b3549411f6f6f779524c4ded6ca621fd80d64b40a70ae7c78aefbf55`

  Read before it was added: it sends and loads nothing, makes no code from
  text, and touches the page only to put a line around a match
  (`element.style`, which the CSP allows). `findbar.js` uses it.

Plain UMD builds loaded with <script> tags; no bundler. To update, `npm pack`
the packages and copy the same files from `package/lib` and `package/css`.
