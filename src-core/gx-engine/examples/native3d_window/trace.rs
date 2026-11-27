//! Opt-in acceptance trace. Latency starts on entry to the received winit event
//! and ends just after a successful surface submission, never at scanout.
use matplotlib_gx_core::interaction::Phase;
use std::{
    fs::File,
    io::{self, Write},
    path::Path,
    time::Instant,
};
use winit::event::{ElementState, MouseButton, WindowEvent};

#[derive(Clone, Copy)]
pub(super) struct View {
    pub phase: Phase,
    pub selected: Option<u64>,
    pub request: Option<u64>,
    pub target: Option<u64>,
    pub point: Option<[f64; 2]>,
    pub xyz: Option<[f64; 3]>,
    pub status: &'static str,
}
#[derive(Clone, Copy)]
pub(super) struct Event {
    seq: u64,
    kind: &'static str,
    time: Instant,
}
pub(super) struct Trace {
    file: File,
    start: Instant,
    seq: u64,
    pending: Option<Event>,
}
impl Trace {
    pub fn new(path: &Path) -> io::Result<Self> {
        let mut file = File::create(path)?;
        writeln!(
            file,
            "record,seq,kind,elapsed_ms,phase,selected,request,target,point_x,point_y,latency_ms,input_seq,width,height,scale,status,display_x,display_y,display_z"
        )?;
        Ok(Self {
            file,
            start: Instant::now(),
            seq: 0,
            pending: None,
        })
    }
    pub fn begin(&mut self, kind: &'static str, time: Instant) -> Event {
        self.seq += 1;
        let event = Event {
            seq: self.seq,
            kind,
            time,
        };
        self.pending = Some(event);
        event
    }
    fn row(
        &mut self,
        record: &str,
        seq: u64,
        kind: &str,
        time: Instant,
        view: View,
        size: [u32; 2],
        scale: f64,
        input: Option<Event>,
    ) -> io::Result<()> {
        let number = |v: Option<u64>| v.map(|n| n.to_string()).unwrap_or_default();
        let x = view.point.map(|p| p[0].to_string()).unwrap_or_default();
        let y = view.point.map(|p| p[1].to_string()).unwrap_or_default();
        let latency = input
            .map(|e| format!("{:.6}", time.duration_since(e.time).as_secs_f64() * 1000.))
            .unwrap_or_default();
        writeln!(
            self.file,
            "{record},{seq},{kind},{:.6},{:?},{},{},{},{x},{y},{latency},{},{},{},{scale},\"{}\",{},{},{}",
            time.duration_since(self.start).as_secs_f64() * 1000.,
            view.phase,
            number(view.selected),
            number(view.request),
            number(view.target),
            number(input.map(|e| e.seq)),
            size[0],
            size[1],
            view.status.replace('"', "\"\""),
            view.xyz.map(|p| p[0].to_string()).unwrap_or_default(),
            view.xyz.map(|p| p[1].to_string()).unwrap_or_default(),
            view.xyz.map(|p| p[2].to_string()).unwrap_or_default()
        )
    }
    pub fn event(
        &mut self,
        event: Event,
        view: View,
        size: [u32; 2],
        scale: f64,
    ) -> io::Result<()> {
        self.row(
            "event", event.seq, event.kind, event.time, view, size, scale, None,
        )
    }
    pub fn ready(&mut self, view: View, size: [u32; 2], scale: f64) -> io::Result<()> {
        self.seq += 1;
        self.row(
            "state",
            self.seq,
            "ready",
            Instant::now(),
            view,
            size,
            scale,
            None,
        )
    }
    pub fn submitted(&mut self, view: View, size: [u32; 2], scale: f64) -> io::Result<()> {
        let input = self.pending.take();
        self.seq += 1;
        self.row(
            "frame",
            self.seq,
            input.map_or("exposure", |e| e.kind),
            Instant::now(),
            view,
            size,
            scale,
            input,
        )
    }
}
pub(super) fn kind(event: &WindowEvent) -> Option<&'static str> {
    Some(match event {
        WindowEvent::MouseInput {
            state,
            button: MouseButton::Left,
            ..
        } => {
            if *state == ElementState::Pressed {
                "press"
            } else {
                "release"
            }
        }
        WindowEvent::CursorMoved { .. } => "move",
        WindowEvent::Focused(true) => "focus_on",
        WindowEvent::Focused(false) => "focus_off",
        WindowEvent::Resized(_) => "resize",
        WindowEvent::ScaleFactorChanged { .. } => "dpi",
        WindowEvent::Occluded(true) => "occluded",
        WindowEvent::Occluded(false) => "visible",
        WindowEvent::KeyboardInput { .. } => "key",
        WindowEvent::MouseWheel { .. } => "wheel",
        WindowEvent::CloseRequested => "close",
        _ => return None,
    })
}
