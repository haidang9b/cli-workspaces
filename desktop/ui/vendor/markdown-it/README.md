Vendored from npm (MIT license, see LICENSE): markdown-it 14.4.0,
`dist/markdown-it.min.js`, a UMD build that defines the global `markdownit`.

Only its parser is used: `markdown.js` builds the page from the tokens with DOM
calls and never uses the HTML it can render. To update, `npm pack markdown-it`
and copy the same file.
