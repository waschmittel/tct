# Browser export: failures go to the policy; the page delivers only whole PDFs

In a browser session (`TCT_WEB`), `p`/`P` skip the export dialog and stream the PDF to the page (`export/web.rs`, `docker/pwa/tct-pwa.js`). That path follows the same contract as every other effect:

- **Failures are the failure policy's** (ADR-0031). `App::open_export_dialog` returns `anyhow::Result`; rendering and sending propagate with `.context("Export failed")`, and `input::settle` toasts the chain (`Export failed: PDF is too large to send (26 MB)`, `Export failed: Broken pipe (os error 32)`). The success toast (`Sent <file> to your browser`) is the effect's own report (ADR-0033). The mode stays where it was; there is no dialog to keep.
- **The sink carries the page's limit.** `App.web_sink` is an `export::web::WebSink` (the terminal stream plus `MAX_PDF_BYTES`, the same 25 MB as `tct-pwa.js`). A PDF over it, or an empty one, is refused before a byte is written. Tests lower the limit (`WebSink::with_max_bytes`) to refuse a real card through `handle_input`.
- **A cut transfer is never delivered.** Only a sink write or flush can fail part way. On the real sink (stdout relayed by `ttyd`) that means the stream itself broke: the next frame fails too and ends the session (terminal I/O is not under the policy), so the page sees nothing after the cut. Should output follow anyway, xterm.js ends the cut sequence at its next ESC and hands it to the receiver. A missing chunk leaves the transfer unfinished (the next index 0 replaces it); for a cut *last* chunk the receiver now requires the PDF trailer: a transfer is delivered only if it starts with `%PDF-` and ends with `%%EOF` (plus an optional end of line), which krilla always writes (pinned by the browser export test). The wire format is unchanged; the pinned literal's payload gained the trailer on both sides.

## Why

- The browser path built its own `Export failed: {e}` toast. It showed only the outermost message, and it was the last effect deciding for itself what a failure means.
- A truncated download is worse than none: the user gets a file that looks like the PDF and is broken.

## Considered and rejected

- **Writing the whole stream in one `write_all`.** A pty write can still fail part way; it saves nothing and doubles the memory for a 25 MB PDF.
- **Announcing the size in the sequence.** Would catch the same cut, but changes the wire format on both sides; the trailer check needs no new field.
- **Sending an abort (CAN) after a failed write.** The stream that just failed would not carry it.
