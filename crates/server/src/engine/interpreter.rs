//! One interpreter of JavaScript and the thread that owns it. An interpreter cannot move
//! between threads, so whoever wants an answer sends the question over a channel and waits
//! for the reply without holding a worker of the server.

use std::cell::Cell;
use std::io::Read as _;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, SendError, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use flate2::read::DeflateDecoder;
use rquickjs::{Context, Ctx, Function, Object, Promise, Runtime, Value};
use tokio::sync::oneshot;

use super::Problem;

/// How much stack a script may use: exactly 16 MiB. With this much, a formula nests about as
/// deep as it does in Node. With one byte more, `rquickjs` 0.15.0 reads the number as "no
/// limit", and a formula nested deep enough then ends the whole server.
const STACK: usize = 16 * 1024 * 1024;

/// The stack of the thread: the limit above, and room for what the interpreter itself puts
/// on the stack between two checks of the limit.
const THREAD_STACK: usize = STACK + 2 * 1024 * 1024;

/// How long the interpreter may take to put itself in order after a call was stopped.
const ORDER: Duration = Duration::from_secs(5);

/// How long after an interpreter did not start it is tried again.
const TRY_AGAIN: Duration = Duration::from_secs(30);

/// Which of the three scripts an interpreter runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Script {
    /// highlight.js, with the languages of `highlight.js/lib/common`.
    Code,
    /// KaTeX, behind the renderers of `@vscode/markdown-it-katex`.
    Formulas,
    /// Mermaid, which only reads a diagram here.
    Diagrams,
}

impl Script {
    /// The name of the thread, and of the script in the log.
    const fn name(self) -> &'static str {
        match self {
            Self::Code => "highlight.js",
            Self::Formulas => "katex",
            Self::Diagrams => "mermaid",
        }
    }

    /// The script as `build.rs` packed it.
    const fn packed(self) -> &'static [u8] {
        match self {
            Self::Code => include_bytes!(concat!(env!("OUT_DIR"), "/hljs.js")),
            Self::Formulas => include_bytes!(concat!(env!("OUT_DIR"), "/katex.js")),
            Self::Diagrams => include_bytes!(concat!(env!("OUT_DIR"), "/mermaid.js")),
        }
    }

    fn source(self) -> Result<String, String> {
        let mut source = String::new();
        DeflateDecoder::new(self.packed()).read_to_string(&mut source).map_err(|error| error.to_string())?;
        Ok(source)
    }
}

/// A question for an interpreter.
pub(super) enum Ask {
    /// The colors of a block of code in a language.
    Color { code: String, language: String },
    /// A formula, in a line or as a block.
    Formula { tex: String, block: bool },
    /// What is wrong with a diagram.
    Problem { text: String },
}

/// What an interpreter answered.
pub(super) enum Answer {
    /// The HTML of a block of code or of a formula.
    Html(String),
    /// What stops a diagram, or nothing.
    Problem(Option<Problem>),
}

/// The call did not end: it ran out of time or of memory, or the interpreter could not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stopped;

struct Job {
    ask: Ask,
    reply: oneshot::Sender<Result<Answer, Stopped>>,
}

/// An interpreter that is made when the first question arrives, and kept.
pub(super) struct Worker {
    script: Script,
    time: Duration,
    memory: usize,
    jobs: Mutex<Option<Sender<Job>>>,
}

impl Worker {
    /// A worker that has no thread and no interpreter yet. `time` is how long one call may
    /// run, and `memory` how many bytes the interpreter may hold.
    pub(super) const fn new(script: Script, time: Duration, memory: usize) -> Self {
        Self { script, time, memory, jobs: Mutex::new(None) }
    }

    /// Asks the interpreter and waits for its answer.
    pub(super) async fn ask(&self, mut ask: Ask) -> Result<Answer, Stopped> {
        // Twice: when the thread is gone, which only a failure inside it does, a new one is made.
        for _ in 0..2 {
            let jobs = self.jobs()?;
            let (reply, answer) = oneshot::channel();
            match jobs.send(Job { ask, reply }) {
                Ok(()) => return answer.await.unwrap_or(Err(Stopped)),
                Err(SendError(job)) => {
                    ask = job.ask;
                    *self.jobs.lock().unwrap_or_else(PoisonError::into_inner) = None;
                }
            }
        }
        Err(Stopped)
    }

    /// The channel to the thread, which is started the first time.
    fn jobs(&self) -> Result<Sender<Job>, Stopped> {
        let mut jobs = self.jobs.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(jobs) = jobs.as_ref() {
            return Ok(jobs.clone());
        }
        let (sender, receiver) = channel();
        let (script, time, memory) = (self.script, self.time, self.memory);
        let thread = std::thread::Builder::new().name(format!("lonely-wiki {}", script.name())).stack_size(THREAD_STACK);
        if let Err(error) = thread.spawn(move || serve(script, time, memory, &receiver)) {
            eprintln!("The thread of {} did not start: {error}", script.name());
            return Err(Stopped);
        }
        *jobs = Some(sender.clone());
        Ok(sender)
    }
}

/// The life of the thread: it answers until nobody can ask any more, which is when the
/// engine is dropped.
fn serve(script: Script, time: Duration, memory: usize, jobs: &Receiver<Job>) {
    let mut interpreter: Option<Interpreter> = None;
    let mut failed: Option<Instant> = None;
    for Job { ask, reply } in jobs {
        // Whoever asked may have gone away while the question waited its turn.
        if reply.is_closed() {
            continue;
        }
        // An interpreter that did not start is not tried again at every question: loading
        // Mermaid takes a sixth of a second, and what stopped it is likely still there.
        if interpreter.is_none() && failed.is_none_or(|at| at.elapsed() >= TRY_AGAIN) {
            match Interpreter::load(script, memory) {
                Ok(loaded) => interpreter = Some(loaded),
                Err(reason) => {
                    eprintln!("The interpreter of {} did not start: {reason}", script.name());
                    failed = Some(Instant::now());
                }
            }
        }
        let Some(running) = interpreter.as_mut() else {
            let _ = reply.send(Err(Stopped));
            continue;
        };
        let answer = running.call(&ask, time);
        if let Err(reason) = &answer {
            eprintln!("{} was stopped: {reason}", script.name());
            // An interpreter that cannot be put in order is dropped, and the next question makes a new one.
            if !running.put_in_order(script, memory) {
                eprintln!("The interpreter of {} is made again.", script.name());
                interpreter = None;
            }
        }
        let _ = reply.send(answer.map_err(|_| Stopped));
    }
}

struct Interpreter {
    context: Context,
    runtime: Runtime,
    /// The script that runs past this moment is stopped.
    deadline: Rc<Cell<Option<Instant>>>,
}

impl Interpreter {
    /// A new interpreter with its limits, and the script loaded in it. Loading has no limit
    /// of time: the script is the wiki's own, and how long it takes depends on the machine.
    fn load(script: Script, memory: usize) -> Result<Self, String> {
        let runtime = Runtime::new().map_err(|error| error.to_string())?;
        runtime.set_memory_limit(memory);
        runtime.set_max_stack_size(STACK);
        let deadline = Rc::new(Cell::new(None::<Instant>));
        let watched = Rc::clone(&deadline);
        runtime.set_interrupt_handler(Some(Box::new(move || watched.get().is_some_and(|at| Instant::now() >= at))));
        let context = Context::full(&runtime).map_err(|error| error.to_string())?;
        let source = script.source()?;
        context.with(|ctx| ctx.eval::<(), _>(source).map_err(|error| thrown(&ctx, &error)))?;
        Ok(Self { context, runtime, deadline })
    }

    /// Runs one call, and stops it when it passes its time. The error says why it did not end.
    fn call(&mut self, ask: &Ask, time: Duration) -> Result<Answer, String> {
        let until = Instant::now() + time;
        self.deadline.set(Some(until));
        let answer = self.context.with(|ctx| answer(&ctx, ask).map_err(|error| thrown(&ctx, &error)));
        self.deadline.set(None);
        answer.map_err(|reason| if Instant::now() >= until { format!("the call took more than {} ms", time.as_millis()) } else { reason })
    }

    /// After a call that was stopped: runs what its promises left waiting, makes the
    /// languages of highlight.js again, and gives back the memory of the call. False when the
    /// interpreter is not fit to answer again.
    fn put_in_order(&mut self, script: Script, memory: usize) -> bool {
        self.deadline.set(Some(Instant::now() + ORDER));
        let fit = self.context.with(|ctx| {
            // A job that throws is taken out, and the next ones run.
            while let Err(error) = ctx.drain_jobs() {
                let _ = error.into_value(&ctx);
                let _ = ctx.catch();
            }
            if script != Script::Code {
                return true;
            }
            // A language of highlight.js that was being prepared when the call stopped would
            // stay half made, so every language is made again from its definition.
            let restored = ctx.globals().get::<_, Function>("restore").and_then(|restore| restore.call::<_, ()>(()));
            if restored.is_err() {
                let _ = ctx.catch();
            }
            restored.is_ok()
        });
        self.deadline.set(None);
        self.runtime.run_gc();
        // What is still held after the garbage is gone is what the next call starts with. Past
        // half of the limit, the next calls would only be stopped again.
        let held = usize::try_from(self.runtime.memory_usage().malloc_size).unwrap_or(usize::MAX);
        fit && held <= memory / 2
    }
}

/// Calls the function of the script that answers a question.
fn answer<'js>(ctx: &Ctx<'js>, ask: &Ask) -> rquickjs::Result<Answer> {
    let globals = ctx.globals();
    match ask {
        Ask::Color { code, language } => {
            let color: Function = globals.get("color")?;
            Ok(Answer::Html(color.call((code.as_str(), language.as_str()))?))
        }
        Ask::Formula { tex, block } => {
            let formula: Function = globals.get("formula")?;
            Ok(Answer::Html(formula.call((tex.as_str(), *block))?))
        }
        Ask::Problem { text } => {
            let problem: Function = globals.get("problem")?;
            let promise: Promise = problem.call((text.as_str(),))?;
            // Mermaid answers with a promise. Running the jobs of the interpreter settles it:
            // nothing in the script waits for the network or for a timer.
            let found: Value<'js> = promise.finish()?;
            let Some(found) = found.into_object() else { return Ok(Answer::Problem(None)) };
            let found: Object<'js> = found;
            Ok(Answer::Problem(Some(Problem { code: found.get("code")?, message: found.get("message")? })))
        }
    }
}

/// The words of a failure, for the log.
fn thrown(ctx: &Ctx<'_>, error: &rquickjs::Error) -> String {
    if !matches!(error, rquickjs::Error::Exception) {
        return error.to_string();
    }
    let value = ctx.catch();
    let text = value.get::<rquickjs::convert::Coerced<String>>().map_or_else(|_| "something that has no words".to_owned(), |text| text.0);
    if value.is_null() { "the interpreter ran out of memory".to_owned() } else { text.chars().take(200).collect() }
}
