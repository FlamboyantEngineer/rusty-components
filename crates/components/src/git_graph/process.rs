//! Running the `git` program on the desktop, off the frame (RC-GIT-GRAPH-2.3).

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use super::log::{GitCommandRunner, GitRead};

type Job = (String, Vec<String>);

/// Runs the `git` program in each repository's directory on a thread of its own, so a long read
/// never holds a frame. A repository is named by its directory. Each finished run is handed out
/// once; the same arguments asked again run again.
#[derive(Debug)]
pub struct GitProcessRunner {
    program: PathBuf,
    running: HashMap<Job, Receiver<Result<String, String>>>,
    repaint: Option<egui::Context>,
}

impl Default for GitProcessRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl GitProcessRunner {
    /// A runner of the `git` found on the path.
    pub fn new() -> Self {
        Self {
            program: PathBuf::from("git"),
            running: HashMap::new(),
            repaint: None,
        }
    }

    /// Runs `program` in place of the `git` on the path.
    #[must_use]
    pub fn program(mut self, program: impl Into<PathBuf>) -> Self {
        self.program = program.into();
        self
    }

    /// Asks `ctx` for a frame when a run finishes, so its result shows without other input.
    #[must_use]
    pub fn repaint(mut self, ctx: egui::Context) -> Self {
        self.repaint = Some(ctx);
        self
    }

    fn start(&self, repository: &str, args: &[String]) -> Receiver<Result<String, String>> {
        let (send, receive) = channel();
        let mut command = Command::new(&self.program);
        // The log reader parses Git's English --shortstat summary.
        command.env("LC_ALL", "C");
        command.arg("-C").arg(repository).args(args);
        let repaint = self.repaint.clone();
        std::thread::spawn(move || {
            let result = match command.output() {
                Ok(output) if output.status.success() => {
                    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
                }
                Ok(output) => Err(String::from_utf8_lossy(&output.stderr).trim().to_owned()),
                Err(error) => Err(error.to_string()),
            };
            // The runner may be gone; then nobody waits for the result.
            drop(send.send(result));
            if let Some(ctx) = repaint {
                ctx.request_repaint();
            }
        });
        receive
    }
}

impl GitCommandRunner for GitProcessRunner {
    fn run(&mut self, repository: &str, args: &[String]) -> GitRead<String> {
        let job = (repository.to_owned(), args.to_vec());
        let receiver = match self.running.remove(&job) {
            Some(receiver) => receiver,
            None => self.start(repository, args),
        };
        match receiver.try_recv() {
            Ok(Ok(output)) => GitRead::Ready(output),
            Ok(Err(reason)) => GitRead::Failed(reason),
            Err(TryRecvError::Empty) => {
                self.running.insert(job, receiver);
                GitRead::Pending
            }
            Err(TryRecvError::Disconnected) => GitRead::Failed("git stopped".to_owned()),
        }
    }
}
