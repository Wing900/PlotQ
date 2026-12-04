//! Upload tracing and capture-local target identities.

use super::*;

impl FrameUploads {
    /// Start recording this frame's upload writes.
    ///
    /// Recording copies each write's bytes, so it is meant for a measurement
    /// frame that is timed separately from the frames used for the p50/p95
    /// figure. Nothing is read back from the GPU.
    pub(crate) fn begin_trace(&mut self) {
        self.trace_ids.clear();
        self.next_trace_id = 1;
        self.trace = Some(Vec::new());
    }

    /// Stop recording and return the writes of the frame just traced.
    pub(crate) fn take_trace(&mut self) -> Option<Vec<UploadTraceEntry>> {
        let trace = self.trace.take();
        self.trace_ids.clear();
        for span in &mut self.spans {
            span.payload = None;
        }
        trace
    }

    /// Whether detailed upload diagnostics are enabled for this capture.
    pub(crate) fn is_tracing(&self) -> bool {
        self.trace.is_some()
    }

    /// Stable identity of one buffer, assigned on first sight.
    ///
    /// Identity is the buffer's own handle, so a buffer that was dropped and
    /// reallocated gets a new id even when it reuses the same size.
    fn trace_id(&mut self, buffer: &wgpu::Buffer) -> u64 {
        if let Some((_, id)) = self.trace_ids.iter().find(|(known, _)| known == buffer) {
            return *id;
        }
        let id = self.next_trace_id;
        self.next_trace_id = self.next_trace_id.wrapping_add(1);
        self.trace_ids.push((buffer.clone(), id));
        id
    }

    /// Record one write into the trace, when a trace is running.
    ///
    /// Called from the staging path, so the recorded order is the order the
    /// frame issued its writes.
    pub(super) fn note_trace(&mut self, span: &Span) {
        let Some(payload) = span.payload.clone() else {
            return;
        };
        if self.trace.is_none() {
            return;
        }
        let Some(target) = span.target.as_ref() else {
            return;
        };
        let target_id = self.trace_id(target);
        let Some(trace) = self.trace.as_mut() else {
            return;
        };
        let sequence = trace.len() as u64;
        trace.push(UploadTraceEntry {
            sequence,
            target_id,
            generation: 0,
            offset: span.offset,
            len: span.len as u64,
            capacity: target.size(),
            source: span.source,
            payload,
        });
    }

    /// Record one write into the trace without a GPU buffer.
    ///
    /// Test-only: the real path derives the buffer identity from the target,
    /// which a device-free test cannot construct.
    #[cfg(test)]
    pub(super) fn note_trace_parts(
        &mut self,
        target_id: u64,
        offset: u64,
        len: u64,
        source: UploadSource,
        payload: Vec<u8>,
    ) {
        let Some(trace) = self.trace.as_mut() else {
            return;
        };
        let sequence = trace.len() as u64;
        trace.push(UploadTraceEntry {
            sequence,
            target_id,
            generation: 0,
            offset,
            len,
            capacity: 0,
            source,
            payload,
        });
    }
}
