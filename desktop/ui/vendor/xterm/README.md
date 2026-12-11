Vendored from npm (MIT license, see LICENSE; the addons share it):

- @xterm/xterm 6.0.0: xterm.js, xterm.css
- @xterm/addon-fit 0.11.0: addon-fit.js
- @xterm/addon-webgl 0.19.0: addon-webgl.js
- @xterm/addon-unicode11 0.9.0: addon-unicode11.js

Plain UMD builds loaded with <script> tags; no bundler. To update, `npm pack`
the packages and copy the same files from `package/lib` and `package/css`.
