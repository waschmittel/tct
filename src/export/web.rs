//! Delivering a PDF to a browser session.
//!
//! In the Docker image `tct` runs on the server behind `ttyd`, so a file
//! written there is out of the user's reach. Instead the PDF travels through
//! the terminal stream as a private OSC sequence that `docker/pwa/tct-pwa.js`
//! turns into a download:
//!
//! ```text
//! ESC ] 7733 ; <index> ; <total> ; <base64 file name> ; <base64 chunk> BEL
//! ```
//!
//! Chunks keep every sequence small; the receiver restarts when it sees
//! index 0. Keep the wire format in step with `tct-pwa.js` — both sides pin it
//! with the same literal in their tests.
//!
//! A refused PDF writes nothing. A write that fails part way means the
//! terminal stream itself broke (`ttyd` gone, the pty hung up): the next frame
//! fails too and ends the session, so the page sees nothing after the cut.
//! Should output follow a cut transfer anyway, xterm.js ends the cut sequence
//! at its first ESC and the receiver still never delivers it: a missing chunk
//! leaves the transfer unfinished, and a cut last chunk lacks the `%%EOF` the
//! receiver requires (ADR-0035).

use std::io::Write;

use anyhow::bail;

use crate::app::base64_encode;

const OSC_CODE: u16 = 7733;
/// A multiple of three so only the final chunk carries base64 padding.
const CHUNK_BYTES: usize = 24 * 1024;
/// Same limit as `tct-pwa.js`, which drops larger transfers.
const MAX_PDF_BYTES: usize = 25 * 1024 * 1024;
const MB: usize = 1024 * 1024;

/// The terminal stream of a browser session (stdout, which `ttyd` relays).
pub struct WebSink {
    out: Box<dyn Write>,
    max_bytes: usize,
}

impl WebSink {
    pub fn new(out: Box<dyn Write>) -> Self {
        Self {
            out,
            max_bytes: MAX_PDF_BYTES,
        }
    }

    /// A lower size limit, so a test card can exceed it.
    #[cfg(test)]
    pub fn with_max_bytes(out: Box<dyn Write>, max_bytes: usize) -> Self {
        Self { out, max_bytes }
    }

    pub fn send(&mut self, file_name: &str, pdf: &[u8]) -> anyhow::Result<()> {
        if pdf.is_empty() {
            bail!("nothing to send");
        }
        if pdf.len() > self.max_bytes {
            // Rounded up: a byte over 25 MB is not "25 MB".
            bail!("PDF is too large to send ({} MB)", pdf.len().div_ceil(MB));
        }
        let name = base64_encode(file_name.as_bytes());
        let total = pdf.len().div_ceil(CHUNK_BYTES);
        for (index, chunk) in pdf.chunks(CHUNK_BYTES).enumerate() {
            write!(
                self.out,
                "\x1b]{OSC_CODE};{index};{total};{name};{}\x07",
                base64_encode(chunk)
            )?;
        }
        self.out.flush()?;
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// A writer whose contents stay readable after it moved into an `App`.
    #[derive(Clone, Default)]
    pub struct SharedBuf(pub Rc<RefCell<Vec<u8>>>);

    impl Write for SharedBuf {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl SharedBuf {
        pub fn sink(&self) -> WebSink {
            WebSink::new(Box::new(self.clone()))
        }
    }

    /// A stream that breaks: it takes `budget` bytes into `buf` — the write
    /// that crosses it only in part — and fails from then on; with
    /// `fail_flush` the flush fails too.
    pub struct BreakingSink {
        pub buf: SharedBuf,
        pub budget: usize,
        pub fail_flush: bool,
    }

    impl BreakingSink {
        pub fn sink(buf: &SharedBuf, budget: usize, fail_flush: bool) -> WebSink {
            WebSink::new(Box::new(Self {
                buf: buf.clone(),
                budget,
                fail_flush,
            }))
        }
    }

    /// The error has a cause, so a toast shows whether it got the whole chain.
    #[derive(Debug)]
    struct HungUp(std::io::Error);

    impl std::fmt::Display for HungUp {
        fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("terminal hung up")
        }
    }

    impl std::error::Error for HungUp {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            Some(&self.0)
        }
    }

    fn hung_up() -> std::io::Error {
        std::io::Error::other(HungUp(std::io::ErrorKind::BrokenPipe.into()))
    }

    impl Write for BreakingSink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if self.budget == 0 {
                return Err(hung_up());
            }
            let n = buf.len().min(self.budget);
            self.budget -= n;
            self.buf.write(&buf[..n])
        }
        fn flush(&mut self) -> std::io::Result<()> {
            if self.fail_flush {
                return Err(hung_up());
            }
            Ok(())
        }
    }

    /// What `send` writes for `pdf` to a stream that does not break.
    pub fn stream(file_name: &str, pdf: &[u8]) -> Vec<u8> {
        let buf = SharedBuf::default();
        buf.sink().send(file_name, pdf).unwrap();
        buf.0.take()
    }

    fn decode(text: &str) -> Vec<u8> {
        const TABLE: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = Vec::new();
        let mut bits = 0u32;
        let mut have = 0;
        for c in text.trim_end_matches('=').chars() {
            bits = (bits << 6) | TABLE.find(c).expect("base64 character") as u32;
            have += 6;
            if have >= 8 {
                have -= 8;
                out.push((bits >> have) as u8);
                bits &= (1 << have) - 1;
            }
        }
        out
    }

    /// One sequence: (index, total, name, bytes).
    pub type Chunk = (usize, usize, String, Vec<u8>);

    /// Split a stream of sequences into its chunks.
    pub fn parse(stream: &[u8]) -> Vec<Chunk> {
        let text = String::from_utf8(stream.to_vec()).unwrap();
        text.split('\x07')
            .filter(|s| !s.is_empty())
            .map(|seq| {
                let body = seq.strip_prefix("\x1b]7733;").expect("OSC 7733 prefix");
                let parts: Vec<&str> = body.split(';').collect();
                assert_eq!(parts.len(), 4, "{body}");
                (
                    parts[0].parse().unwrap(),
                    parts[1].parse().unwrap(),
                    String::from_utf8(decode(parts[2])).unwrap(),
                    decode(parts[3]),
                )
            })
            .collect()
    }

    #[test]
    fn the_wire_format_is_pinned_for_the_browser_side() {
        assert_eq!(
            String::from_utf8(stream("a b.pdf", b"%PDF-1.7\n%%EOF\n")).unwrap(),
            "\x1b]7733;0;1;YSBiLnBkZg==;JVBERi0xLjcKJSVFT0YK\x07"
        );
    }

    #[test]
    fn large_pdfs_are_split_into_ordered_chunks_that_reassemble() {
        let pdf: Vec<u8> = (0..60_000u32).map(|i| (i % 251) as u8).collect();
        let parts = parse(&stream("big.pdf", &pdf));
        assert_eq!(parts.len(), 3);
        for (i, (index, total, name, _)) in parts.iter().enumerate() {
            assert_eq!((*index, *total, name.as_str()), (i, 3, "big.pdf"));
        }
        let joined: Vec<u8> = parts.into_iter().flat_map(|p| p.3).collect();
        assert_eq!(joined, pdf);
    }

    #[test]
    fn an_empty_pdf_is_refused() {
        let buf = SharedBuf::default();
        assert!(buf.sink().send("x.pdf", b"").is_err());
        assert!(buf.0.borrow().is_empty());
    }

    #[test]
    fn oversized_pdfs_are_refused_without_writing() {
        let buf = SharedBuf::default();
        let err = buf
            .sink()
            .send("x.pdf", &vec![0u8; MAX_PDF_BYTES + 1])
            .unwrap_err();
        assert_eq!(err.to_string(), "PDF is too large to send (26 MB)");
        assert!(buf.0.borrow().is_empty());
    }

    #[test]
    fn the_limit_is_inclusive() {
        let buf = SharedBuf::default();
        let mut sink = WebSink::with_max_bytes(Box::new(buf.clone()), 4);
        sink.send("x.pdf", b"1234").unwrap();
        assert!(sink.send("x.pdf", b"12345").is_err());
        assert_eq!(parse(&buf.0.borrow()).len(), 1, "only the first was sent");
    }

    #[test]
    fn a_stream_that_breaks_fails_the_send() {
        let pdf = vec![7u8; 2 * CHUNK_BYTES];
        let full = stream("x.pdf", &pdf);
        for (budget, fail_flush) in [(0, false), (full.len() / 2, false), (full.len(), true)] {
            let buf = SharedBuf::default();
            let err = BreakingSink::sink(&buf, budget, fail_flush)
                .send("x.pdf", &pdf)
                .unwrap_err();
            assert_eq!(err.to_string(), "terminal hung up");
            assert_eq!(*buf.0.borrow(), full[..budget], "budget {budget}");
        }
    }
}
