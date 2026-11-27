//! Parser incremental de Server-Sent Events.

/// Evento SSE completo (cerrado por una línea en blanco).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    pub event: Option<String>,
    pub data: String,
}

/// Acumula bytes recibidos por trozos y emite los eventos completos.
///
/// Tolera eventos y líneas partidos entre trozos y finales de línea `\r\n`.
#[derive(Debug, Default)]
pub struct SseParser {
    buffer: Vec<u8>,
    event: Option<String>,
    data: Vec<String>,
}

impl SseParser {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<SseEvent> {
        self.buffer.extend_from_slice(chunk);
        let mut events = Vec::new();
        let mut consumed = 0;
        while let Some(offset) = self.buffer[consumed..].iter().position(|&b| b == b'\n') {
            let end = consumed + offset;
            let line = self.buffer[consumed..end]
                .strip_suffix(b"\r")
                .unwrap_or(&self.buffer[consumed..end]);
            let line = String::from_utf8_lossy(line).into_owned();
            consumed = end + 1;
            if let Some(event) = self.process_line(&line) {
                events.push(event);
            }
        }
        self.buffer.drain(..consumed);
        events
    }

    /// Llamar cuando la entrada terminó: vacía la línea pendiente y emite el
    /// último evento aunque falte la línea en blanco final.
    pub fn finish(&mut self) -> Vec<SseEvent> {
        let mut events = Vec::new();
        if !self.buffer.is_empty() {
            let buffer = std::mem::take(&mut self.buffer);
            let line = buffer.strip_suffix(b"\r").unwrap_or(&buffer);
            let line = String::from_utf8_lossy(line).into_owned();
            events.extend(self.process_line(&line));
        }
        events.extend(self.process_line(""));
        events
    }

    fn process_line(&mut self, line: &str) -> Option<SseEvent> {
        if line.is_empty() {
            let event = self.event.take();
            if self.data.is_empty() {
                return None;
            }
            let data = std::mem::take(&mut self.data).join("\n");
            return Some(SseEvent { event, data });
        }
        if line.starts_with(':') {
            return None;
        }
        let (field, value) = match line.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (line, ""),
        };
        match field {
            "event" => self.event = Some(value.to_owned()),
            "data" => self.data.push(value.to_owned()),
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_split_across_chunks() {
        let mut parser = SseParser::default();
        assert!(parser.push(b"event: a\nda").is_empty());
        let events = parser.push(b"ta: {\"x\":1}\n\n");
        assert_eq!(
            events,
            vec![SseEvent {
                event: Some("a".into()),
                data: "{\"x\":1}".into()
            }]
        );
    }

    #[test]
    fn sse_crlf() {
        let mut parser = SseParser::default();
        let events = parser.push(b"event: b\r\ndata: hola\r\n\r\n");
        assert_eq!(
            events,
            vec![SseEvent {
                event: Some("b".into()),
                data: "hola".into()
            }]
        );
    }

    #[test]
    fn sse_multiple_events_one_chunk() {
        let mut parser = SseParser::default();
        let events =
            parser.push(b"data: uno\n\nevent: x\ndata: dos\n\n: comentario\n\ndata: tres\n\n");
        assert_eq!(
            events,
            vec![
                SseEvent {
                    event: None,
                    data: "uno".into()
                },
                SseEvent {
                    event: Some("x".into()),
                    data: "dos".into()
                },
                SseEvent {
                    event: None,
                    data: "tres".into()
                },
            ]
        );
    }

    #[test]
    fn sse_multiline_data_and_crlf_split_between_chunks() {
        let mut parser = SseParser::default();
        assert!(parser.push(b"data: a\r").is_empty());
        assert!(parser.push(b"\ndata: b\r\n\r").is_empty());
        let events = parser.push(b"\n");
        assert_eq!(
            events,
            vec![SseEvent {
                event: None,
                data: "a\nb".into()
            }]
        );
    }

    #[test]
    fn finish_flushes_event_without_trailing_blank_line() {
        let mut parser = SseParser::default();
        assert!(parser.push(b"event: x\ndata: fin\n").is_empty());
        assert_eq!(
            parser.finish(),
            vec![SseEvent {
                event: Some("x".into()),
                data: "fin".into()
            }]
        );
        assert!(parser.finish().is_empty());
    }

    #[test]
    fn finish_flushes_pending_partial_line() {
        let mut parser = SseParser::default();
        assert!(parser.push(b"data: a\ndata: b").is_empty());
        assert_eq!(
            parser.finish(),
            vec![SseEvent {
                event: None,
                data: "a\nb".into()
            }]
        );
    }

    #[test]
    fn finish_without_pending_data_is_empty() {
        let mut parser = SseParser::default();
        assert!(parser.finish().is_empty());
        assert_eq!(parser.push(b"data: ok\n\n").len(), 1);
        assert!(parser.finish().is_empty());
    }
}
