#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::collections::HashMap;
use std::io::{BufReader, Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use voice_speech::protocol::{
    self, bytes_to_samples, samples_to_bytes, Answer, Call, Message, Request,
};
use voice_speech::{reason, HearingEvent};

mod decode;
mod file;
mod hearing;
mod model;
mod recognizer;

use hearing::Hearing;
use recognizer::Recognizer;

type Reply = (Result<Answer, String>, Vec<u8>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Helper {
    output: Mutex<Box<dyn Write + Send>>,
    closed: std::sync::atomic::AtomicBool,
    next: AtomicU64,
    recognizers: Mutex<HashMap<u64, Arc<Recognizer>>>,
    hearings: Mutex<HashMap<u64, Arc<Hearing>>>,
}

fn done() -> Reply {
    (Ok(Answer::Done), Vec::new())
}

fn failed(error: String) -> Reply {
    (Err(error), Vec::new())
}

impl Helper {
    fn write(&self, message: &Message, payload: &[u8]) {
        if self.closed.load(Ordering::SeqCst) {
            return;
        }
        let mut output = lock(&self.output);
        if protocol::write_frame(&mut *output, message, payload).is_err() {
            self.closed.store(true, Ordering::SeqCst);
        }
    }

    fn reply(&self, id: u64, (answer, payload): Reply) {
        self.write(&Message::Reply { id, answer }, &payload);
    }

    fn handle(&self) -> u64 {
        self.next.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn recognizer(&self, handle: u64) -> Result<Arc<Recognizer>, String> {
        lock(&self.recognizers)
            .get(&handle)
            .cloned()
            .ok_or_else(|| reason("model"))
    }

    fn hearing(&self, handle: u64) -> Option<Arc<Hearing>> {
        lock(&self.hearings).get(&handle).cloned()
    }

    fn take(self: &Arc<Self>, call: Call, payload: Vec<u8>) {
        let Call { id, request } = call;
        match request {
            Request::OpenHearing { .. }
            | Request::Push { .. }
            | Request::Flush { .. }
            | Request::Reset { .. }
            | Request::Remove { .. }
            | Request::CloseHearing { .. }
            | Request::Forget { .. } => {
                let reply = self.quick(request, &payload);
                self.reply(id, reply);
            }
            _ => {
                let helper = self.clone();
                let started = std::thread::Builder::new().spawn(move || {
                    let reply = helper.slow(request, payload);
                    helper.reply(id, reply);
                });
                if started.is_err() {
                    self.reply(id, failed(reason("failed")));
                }
            }
        }
    }

    fn quick(self: &Arc<Self>, request: Request, payload: &[u8]) -> Reply {
        match request {
            Request::OpenHearing { recognizer, vad } => {
                let recognizer = match self.recognizer(recognizer) {
                    Ok(recognizer) => recognizer,
                    Err(error) => return failed(error),
                };
                let handle = self.handle();
                let helper = self.clone();
                let hearing = Hearing::open(recognizer, vad, move |event: HearingEvent| {
                    helper.write(
                        &Message::Event {
                            hearing: handle,
                            event,
                        },
                        &[],
                    );
                });
                lock(&self.hearings).insert(handle, Arc::new(hearing));
                (Ok(Answer::Opened { handle }), Vec::new())
            }
            Request::Push { hearing, input } => match self.hearing(hearing) {
                Some(open) => match open.push(&input, &bytes_to_samples(payload)) {
                    Ok(()) => done(),
                    Err(error) => failed(error),
                },
                None => failed(reason("failed")),
            },
            Request::Flush { hearing, input } => {
                if let Some(open) = self.hearing(hearing) {
                    open.flush(&input);
                }
                done()
            }
            Request::Reset { hearing, input } => {
                if let Some(open) = self.hearing(hearing) {
                    open.reset(&input);
                }
                done()
            }
            Request::Remove { hearing, input } => {
                if let Some(open) = self.hearing(hearing) {
                    open.remove(&input);
                }
                done()
            }
            Request::CloseHearing { hearing } => {
                let open = lock(&self.hearings).remove(&hearing);
                if let Some(open) = open {
                    open.close();
                }
                done()
            }
            Request::Forget { handle } => {
                lock(&self.recognizers).remove(&handle);
                done()
            }
            _ => failed(reason("failed")),
        }
    }

    fn slow(&self, request: Request, payload: Vec<u8>) -> Reply {
        let phrases = |found: Result<Vec<voice_speech::Phrase>, String>| match found {
            Ok(phrases) => (Ok(Answer::Phrases { phrases }), Vec::new()),
            Err(error) => failed(error),
        };
        match request {
            Request::OpenRecognizer { spec, language } => {
                match Recognizer::open(&spec, language.as_deref()) {
                    Ok(recognizer) => {
                        let handle = self.handle();
                        lock(&self.recognizers).insert(handle, Arc::new(recognizer));
                        (Ok(Answer::Opened { handle }), Vec::new())
                    }
                    Err(error) => failed(error),
                }
            }
            Request::Recognize { recognizer, offset } => match self.recognizer(recognizer) {
                Ok(recognizer) => {
                    let phrase = recognizer.recognize(&bytes_to_samples(&payload), offset);
                    (Ok(Answer::Phrase { phrase }), Vec::new())
                }
                Err(error) => failed(error),
            },
            Request::RecognizeSamples { recognizer, vad } => {
                phrases(self.recognizer(recognizer).and_then(|recognizer| {
                    file::recognize_samples(&recognizer, &vad, &bytes_to_samples(&payload))
                }))
            }
            Request::RecognizeFile {
                recognizer,
                vad,
                extension,
            } => phrases(self.recognizer(recognizer).and_then(|recognizer| {
                file::recognize_file(&recognizer, &vad, payload, extension.as_deref())
            })),
            Request::DecodeFile { extension } => {
                match decode::decode_bytes(payload, extension.as_deref()) {
                    Ok(samples) => (Ok(Answer::Samples), samples_to_bytes(&samples)),
                    Err(error) => failed(error),
                }
            }
            Request::Resample { rate } => {
                let samples = decode::resample(&bytes_to_samples(&payload), rate);
                (Ok(Answer::Samples), samples_to_bytes(&samples))
            }
            _ => failed(reason("failed")),
        }
    }
}

pub fn serve(input: impl Read, output: impl Write + Send + 'static) {
    let helper = Arc::new(Helper {
        output: Mutex::new(Box::new(output)),
        closed: std::sync::atomic::AtomicBool::new(false),
        next: AtomicU64::new(0),
        recognizers: Mutex::default(),
        hearings: Mutex::default(),
    });
    let mut input = BufReader::new(input);
    while let Ok(Some((call, payload))) = protocol::read_frame::<Call>(&mut input) {
        helper.take(call, payload);
    }
    for (_, hearing) in lock(&helper.hearings).drain() {
        hearing.close();
    }
}
