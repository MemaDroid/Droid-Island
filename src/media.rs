use std::sync::{
    Mutex, OnceLock,
    mpsc::{self, Receiver, Sender},
};
use std::thread;
use std::time::Duration;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as SessionManager;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

#[derive(Clone, Default)]
pub struct State {
    pub title: String,
    pub artist: String,
    pub source: String,
    pub playing: bool,
}

#[derive(Clone, Copy)]
pub enum Command {
    Toggle,
    Next,
    Previous,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();
static SENDER: OnceLock<Sender<Command>> = OnceLock::new();

pub fn state() -> State {
    STATE
        .get_or_init(|| Mutex::new(State::default()))
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

pub fn start() {
    let (tx, rx) = mpsc::channel();
    let _ = SENDER.set(tx);
    thread::Builder::new()
        .name("island-media".into())
        .spawn(move || worker(rx))
        .ok();
}

pub fn send(command: Command) {
    if let Some(sender) = SENDER.get() {
        let _ = sender.send(command);
    }
}

fn worker(rx: Receiver<Command>) {
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    let mut pending = None;
    let mut manager = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(900)) {
            Ok(command) => pending = Some(command),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }

        if manager.is_none() {
            manager = SessionManager::RequestAsync()
                .ok()
                .and_then(|op| op.join().ok());
        }
        let session = manager
            .as_ref()
            .and_then(|manager| manager.GetCurrentSession().ok());
        let Some(session) = session else {
            set_state(State::default());
            if let Some(command) = pending.take() {
                let _ = command;
            }
            continue;
        };

        if let Some(command) = pending.take() {
            match command {
                Command::Toggle => {
                    if let Ok(operation) = session.TryTogglePlayPauseAsync() {
                        let _ = operation.join();
                    }
                }
                Command::Next => {
                    if let Ok(operation) = session.TrySkipNextAsync() {
                        let _ = operation.join();
                    }
                }
                Command::Previous => {
                    if let Ok(operation) = session.TrySkipPreviousAsync() {
                        let _ = operation.join();
                    }
                }
            }
        }

        let props = session
            .TryGetMediaPropertiesAsync()
            .ok()
            .and_then(|op| op.join().ok());
        let playback = session
            .GetPlaybackInfo()
            .ok()
            .and_then(|info| info.PlaybackStatus().ok());
        let current = State {
            title: props
                .as_ref()
                .and_then(|p| p.Title().ok())
                .map(|s| s.to_string_lossy())
                .unwrap_or_default(),
            artist: props
                .as_ref()
                .and_then(|p| p.Artist().ok())
                .map(|s| s.to_string_lossy())
                .unwrap_or_default(),
            source: session
                .SourceAppUserModelId()
                .ok()
                .map(|s| s.to_string_lossy())
                .unwrap_or_default(),
            playing: playback.map(|p| p.0 == 4).unwrap_or(false),
        };
        set_state(current);
    }
}

fn set_state(state: State) {
    if let Ok(mut current) = STATE.get_or_init(|| Mutex::new(State::default())).lock() {
        *current = state;
    }
}
