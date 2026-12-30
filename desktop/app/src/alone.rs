//! One moru at a time works with a folder of packs. Whoever starts it once more means the one that is there, and that one has to show its
//! window before the new one goes. The new one takes its place when it is on its way out, and when it hangs and the person says so.

use std::{
    fs::{self, File, TryLockError},
    io::{self, ErrorKind, Read, Write},
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    path::Path,
    thread,
    time::{Duration, Instant},
};

use moru_engine::Process;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::{tell, wish::Wish};

const LOCK: &str = "running.lock";
/// Where the one that is there listens, and which process it is.
const HERE: &str = "running.port";
/// Several may wait for it. The one that has this asks the person.
const ASKING: &str = "asking.lock";
const PAUSE: Duration = Duration::from_millis(100);
/// So long a message may take, on a computer that is busy.
const TALK: Duration = Duration::from_secs(2);
/// Longer than any wish.
const MOST: u64 = 1024;
/// Has it end. No wish is called that.
const END: &str = "end";
/// Its answer once it has a window.
const SEEN: &[u8] = b"seen";

/// Held as long as the program runs.
pub struct Alone {
    _lock: Option<File>,
    knock: UnboundedSender<Knock>,
    knocks: UnboundedReceiver<Knock>,
}

/// What somebody outside wants.
pub enum Knock {
    Wish(Wish, Seen),
    /// Another moru takes this one's place.
    End,
}

/// Tells the moru that was started once more that there is a window. Without it, that one knows that none comes.
#[derive(Default)]
pub struct Seen(Option<TcpStream>);

impl Seen {
    pub fn tell(self) {
        if let Some(mut waits) = self.0 {
            waits.write_all(SEEN).ok();
        }
    }
}

impl Alone {
    /// None when another one has shown its window instead, or can't be ended.
    pub fn at(root: &Path, wish: &Wish) -> Option<Self> {
        let lock = match lock(root, LOCK) {
            Ok(Some(lock)) => Some(lock),
            Ok(None) => match follow(root, wish, &PATIENCE, tell::to_end) {
                Other::Shown => return None,
                Other::Gone(lock) => Some(lock),
                Other::Stays => {
                    log::error!("the other moru can't be ended");
                    tell::not_ended();
                    return None;
                }
            },
            // Where nothing can be written, two of them can't spoil anything either.
            Err(error) => {
                log::warn!("{}: {error}", root.display());
                None
            }
        };
        Some(Self::with(root, lock))
    }

    fn with(root: &Path, lock: Option<File>) -> Self {
        let (knock, knocks) = unbounded_channel();
        if lock.is_some() {
            let (root, knock) = (root.to_owned(), knock.clone());
            thread::spawn(move || {
                if let Err(error) = listen(&root, &knock) {
                    log::warn!("nobody can have this moru come forward: {error}");
                }
            });
        }
        Self {
            _lock: lock,
            knock,
            knocks,
        }
    }

    /// For wishes that come another way than by starting the program once more.
    pub fn door(&self) -> impl Fn(Wish) + 'static + use<> {
        let knock = self.knock.clone();
        move |wish| {
            knock.send(Knock::Wish(wish, Seen::default())).ok();
        }
    }

    /// Waits until somebody wants something more.
    pub async fn knocked(&mut self) -> Option<Knock> {
        self.knocks.recv().await
    }
}

fn listen(root: &Path, knock: &UnboundedSender<Knock>) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let process = Process::of(std::process::id()).ok_or(ErrorKind::NotFound)?;
    let here = Here {
        port: listener.local_addr()?.port(),
        process,
    };
    here.write(root)?;
    for knocked in listener.incoming().flatten() {
        if knock.send(heard(knocked)).is_err() {
            break;
        }
    }
    Ok(())
}

/// Who says nothing that can be read wants to see moru.
fn heard(mut knocked: TcpStream) -> Knock {
    let mut message = String::new();
    let read = knocked
        .set_read_timeout(Some(TALK))
        .and_then(|()| (&mut knocked).take(MOST).read_to_string(&mut message));
    match read {
        Ok(_) if message == END => Knock::End,
        Ok(_) => Knock::Wish(Wish::heard(&message), Seen(Some(knocked))),
        Err(_) => Knock::Wish(Wish::See, Seen(Some(knocked))),
    }
}

/// None when another one has it.
fn lock(root: &Path, name: &str) -> io::Result<Option<File>> {
    fs::create_dir_all(root)?;
    let file = File::create(root.join(name))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// The one that is there.
struct Here {
    port: u16,
    process: Process,
}

impl Here {
    fn write(&self, root: &Path) -> io::Result<()> {
        let Process { pid, born } = self.process;
        fs::write(root.join(HERE), format!("{} {pid} {born}\n", self.port))
    }

    /// None while it isn't written to its end.
    fn read(root: &Path) -> Option<Self> {
        let text = fs::read_to_string(root.join(HERE)).ok()?;
        let mut numbers = text.strip_suffix('\n')?.split(' ');
        Some(Self {
            port: numbers.next()?.parse().ok()?,
            process: Process {
                pid: numbers.next()?.parse().ok()?,
                born: numbers.next()?.parse().ok()?,
            },
        })
    }

    fn say(&self, words: &str) -> io::Result<TcpStream> {
        let there = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let mut there = TcpStream::connect_timeout(&there, PAUSE)?;
        there.write_all(words.as_bytes())?;
        there.shutdown(Shutdown::Write)?;
        there.set_read_timeout(Some(PAUSE))?;
        Ok(there)
    }
}

/// How long to wait for the one that is there.
struct Patience {
    /// For its window, before the person is asked.
    window: Duration,
    /// Before he is asked once more, if he wants to wait.
    more: Duration,
    /// For it to end in good order.
    end: Duration,
    /// For its place, once it was ended.
    place: Duration,
}

const PATIENCE: Patience = Patience {
    window: Duration::from_secs(10),
    more: Duration::from_secs(30),
    end: Duration::from_secs(2),
    place: Duration::from_secs(5),
};

/// What became of the one that was there.
enum Other {
    Shown,
    /// Its place is this one's.
    Gone(File),
    /// It should end, and doesn't.
    Stays,
}

/// Whether the one that doesn't answer shall end.
pub trait Question {
    /// None as long as the person hasn't said.
    fn answer(&mut self) -> Option<bool>;
}

enum Stage<Q> {
    Waits {
        until: Instant,
    },
    Asks {
        question: Q,
        _only: File,
    },
    Ends {
        process: Option<Process>,
        until: Instant,
    },
    Ended {
        until: Instant,
    },
}

/// Has the one that is there show itself, and stays until it did or is gone.
fn follow<Q: Question>(
    root: &Path,
    wish: &Wish,
    patience: &Patience,
    ask: impl Fn() -> Option<Q>,
) -> Other {
    let_it_forward();
    let after = |time: Duration| Instant::now() + time;
    let mut visit = None;
    let mut stage: Stage<Q> = Stage::Waits {
        until: after(patience.window),
    };
    loop {
        if let Ok(Some(lock)) = lock(root, LOCK) {
            return Other::Gone(lock);
        }
        match visit.as_mut().map(answer) {
            Some(Ok(true)) => return Other::Shown,
            Some(Ok(false)) => {}
            Some(Err(_)) => {
                visit = None;
                thread::sleep(PAUSE);
            }
            None => {
                visit = Here::read(root).and_then(|here| here.say(&wish.to_string()).ok());
                thread::sleep(PAUSE);
            }
        }
        let next = match &mut stage {
            Stage::Waits { until } if *until <= Instant::now() => match lock(root, ASKING) {
                Ok(Some(only)) => {
                    log::warn!("another moru has {}, and shows no window", root.display());
                    Some(match ask() {
                        Some(question) => Stage::Asks {
                            question,
                            _only: only,
                        },
                        None => Stage::Waits {
                            until: after(patience.more),
                        },
                    })
                }
                _ => None,
            },
            Stage::Asks { question, .. } => question.answer().map(|ends| match ends {
                true => {
                    let here = Here::read(root);
                    if let Some(here) = &here {
                        here.say(END).ok();
                    }
                    Stage::Ends {
                        process: here.map(|here| here.process),
                        until: after(patience.end),
                    }
                }
                false => Stage::Waits {
                    until: after(patience.more),
                },
            }),
            Stage::Ends { process, until } if *until <= Instant::now() => {
                log::warn!("the other moru is ended: {process:?}");
                if let Some(process) = process {
                    process.kill();
                }
                Some(Stage::Ended {
                    until: after(patience.place),
                })
            }
            Stage::Ended { until } if *until <= Instant::now() => return Other::Stays,
            _ => None,
        };
        if let Some(next) = next {
            stage = next;
        }
    }
}

/// Whether it has shown its window by now. An error when it won't.
fn answer(there: &mut TcpStream) -> io::Result<bool> {
    let mut word = [0; SEEN.len()];
    match there.read(&mut word) {
        Ok(_) if word == SEEN => Ok(true),
        Ok(_) => Err(ErrorKind::UnexpectedEof.into()),
        Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
            Ok(false)
        }
        Err(error) => Err(error),
    }
}

/// Windows lets a program come forward only when the one the person has just used allows it.
#[cfg(windows)]
#[allow(unsafe_code)]
fn let_it_forward() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
    // SAFETY: it takes a number and nothing else.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

#[cfg(not(windows))]
fn let_it_forward() {}

#[cfg(test)]
mod tests;
