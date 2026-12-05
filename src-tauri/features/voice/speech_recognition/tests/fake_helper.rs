use std::collections::HashMap;
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use agents_link::{ChannelReader, ChannelWriter, Link, Priority, Service};

use voice_speech::protocol::{
    bytes_to_samples, read_frame, samples_to_bytes, write_frame, Answer, Call, Message, Request,
};
use voice_speech::{
    decode_file, reason, recognize_file, recognize_samples, resample, use_worker, Hearing,
    HearingEvent, HearingFamily, HearingSpec, Phrase, Recognizer, VadSpec, SAMPLE_RATE,
};

fn main() {
    let tests: &[(&str, fn())] = &[
        (
            "without_a_helper_nothing_opens",
            without_a_helper_nothing_opens,
        ),
        (
            "a_recognizer_opens_once_and_hears_samples",
            a_recognizer_opens_once_and_hears_samples,
        ),
        (
            "a_failed_recognition_is_an_empty_phrase_in_place",
            a_failed_recognition_is_an_empty_phrase_in_place,
        ),
        (
            "files_and_samples_come_back_as_phrases",
            files_and_samples_come_back_as_phrases,
        ),
        (
            "decoding_a_file_returns_its_samples",
            decoding_a_file_returns_its_samples,
        ),
        (
            "resampling_skips_the_helper_at_its_own_rate",
            resampling_skips_the_helper_at_its_own_rate,
        ),
        ("a_refused_model_is_its_error", a_refused_model_is_its_error),
        (
            "a_dropped_recognizer_is_forgotten",
            a_dropped_recognizer_is_forgotten,
        ),
        (
            "hearing_routes_its_events_to_its_listener",
            hearing_routes_its_events_to_its_listener,
        ),
        (
            "a_closed_hearing_takes_nothing_more",
            a_closed_hearing_takes_nothing_more,
        ),
        (
            "a_helper_that_stops_fails_its_calls_and_starts_again",
            a_helper_that_stops_fails_its_calls_and_starts_again,
        ),
        (
            "a_helper_that_stops_while_closing_still_closes",
            a_helper_that_stops_while_closing_still_closes,
        ),
    ];
    let filter: Vec<String> = std::env::args()
        .skip(1)
        .filter(|arg| !arg.starts_with('-'))
        .collect();
    let mut ran = 0;
    for (name, test) in tests {
        if !filter.is_empty() && !filter.iter().any(|wanted| name.contains(wanted.as_str())) {
            continue;
        }
        test();
        ran += 1;
        println!("test {name} ... ok");
    }
    println!("\ntest result: ok. {ran} passed");
}

fn reply(output: &mut impl Write, id: u64, answer: Result<Answer, String>, payload: &[u8]) {
    let message = Message::Reply { id, answer };
    write_frame(output, &message, payload).expect("the app reads the reply");
}

fn event(output: &mut impl Write, hearing: u64, event: HearingEvent) {
    write_frame(output, &Message::Event { hearing, event }, &[]).expect("the app reads events");
}

fn phrase(text: String, start: f64) -> Phrase {
    Phrase {
        text,
        start,
        end: start + 1.0,
        words: Vec::new(),
    }
}

fn serve(input: impl Read, mut output: impl Write) {
    let mut input = BufReader::new(input);
    let mut next = 7;
    let mut forgotten: Vec<u64> = Vec::new();
    let mut opened: HashMap<u64, String> = HashMap::new();
    let mut die_on_close = false;
    while let Ok(Some((Call { id, request }, payload))) = read_frame::<Call>(&mut input) {
        match request {
            Request::OpenRecognizer { spec, language } => {
                if language.as_deref() == Some("refuse") {
                    reply(&mut output, id, Err(reason("model")), &[]);
                    continue;
                }
                let handle = next;
                next += 1;
                let name = format!("{:?}:{}", spec.family, spec.files.len());
                opened.insert(handle, name);
                reply(&mut output, id, Ok(Answer::Opened { handle }), &[]);
            }
            Request::Recognize { recognizer, offset } => {
                if offset < 0.0 || !opened.contains_key(&recognizer) {
                    reply(&mut output, id, Err("no".into()), &[]);
                    continue;
                }
                let heard = bytes_to_samples(&payload).len();
                let phrase = phrase(format!("{heard} samples on {recognizer}"), offset);
                reply(&mut output, id, Ok(Answer::Phrase { phrase }), &[]);
            }
            Request::RecognizeSamples { recognizer, vad } => {
                let heard = bytes_to_samples(&payload).len();
                let text = format!("{heard} by {recognizer} with {}", vad.model.display());
                let phrases = vec![phrase(text, 0.0)];
                reply(&mut output, id, Ok(Answer::Phrases { phrases }), &[]);
            }
            Request::RecognizeFile { recognizer, .. } => {
                let name = String::from_utf8_lossy(&payload).into_owned();
                match name.as_str() {
                    "missing.wav" => reply(&mut output, id, Err(reason("file")), &[]),
                    "odd.wav" => reply(&mut output, id, Ok(Answer::Done), &[]),
                    "forgotten.wav" => {
                        let text = format!("{forgotten:?}");
                        let phrases = vec![phrase(text, 0.0)];
                        reply(&mut output, id, Ok(Answer::Phrases { phrases }), &[]);
                    }
                    _ => {
                        let phrases = vec![
                            phrase(format!("{name} on {recognizer}"), 0.0),
                            phrase("and more".into(), 1.0),
                        ];
                        reply(&mut output, id, Ok(Answer::Phrases { phrases }), &[]);
                    }
                }
            }
            Request::DecodeFile { .. } => match String::from_utf8_lossy(&payload).as_ref() {
                "crash.wav" => return,
                "odd.wav" => reply(&mut output, id, Ok(Answer::Done), &[]),
                _ => {
                    let samples = samples_to_bytes(&[0.5, -0.5, 0.25]);
                    reply(&mut output, id, Ok(Answer::Samples), &samples);
                }
            },
            Request::Resample { rate } => {
                if rate == 1 {
                    reply(&mut output, id, Err("rate".into()), &[]);
                    continue;
                }
                let samples = bytes_to_samples(&payload);
                let kept: Vec<f32> = samples.iter().step_by(2).copied().collect();
                reply(
                    &mut output,
                    id,
                    Ok(Answer::Samples),
                    &samples_to_bytes(&kept),
                );
            }
            Request::OpenHearing { recognizer, .. } => {
                let handle = next;
                next += 1;
                opened.insert(handle, format!("hearing on {recognizer}"));
                reply(&mut output, id, Ok(Answer::Opened { handle }), &[]);
            }
            Request::Push { hearing, input } => {
                if input == "die" {
                    die_on_close = true;
                }
                event(
                    &mut output,
                    hearing,
                    HearingEvent::Started {
                        input: input.clone(),
                    },
                );
                let heard = bytes_to_samples(&payload).len();
                let phrase = phrase(format!("{heard} pushed"), 0.0);
                event(&mut output, hearing, HearingEvent::Heard { input, phrase });
                reply(&mut output, id, Ok(Answer::Done), &[]);
            }
            Request::Flush { hearing, input } => {
                event(&mut output, hearing, HearingEvent::Stopped { input });
                reply(&mut output, id, Ok(Answer::Done), &[]);
            }
            Request::Reset { .. } | Request::Remove { .. } => {
                reply(&mut output, id, Ok(Answer::Done), &[]);
            }
            Request::CloseHearing { hearing } => {
                if die_on_close {
                    return;
                }
                event(&mut output, hearing, HearingEvent::Closed);
                reply(&mut output, id, Ok(Answer::Done), &[]);
            }
            Request::Forget { handle } => forgotten.push(handle),
        }
    }
}

fn connect(priority: Priority) -> Result<(ChannelReader, ChannelWriter), String> {
    static LINK: Mutex<Option<Arc<Link>>> = Mutex::new(None);
    let mut link = LINK.lock().unwrap();
    if link.is_none() {
        let (worker_in, misty_in) = std::io::pipe().unwrap();
        let (misty_out, worker_out) = std::io::pipe().unwrap();
        std::thread::spawn(move || {
            agents_link::serve(worker_in, worker_out, |service, _, reader, writer| {
                assert_eq!(service, Service::Hearing);
                serve(reader, writer);
            });
        });
        *link = Some(Link::new(misty_in, misty_out, || {}).unwrap());
    }
    link.as_ref()
        .unwrap()
        .open(Service::Hearing, priority)
        .map_err(|error| error.to_string())
}

fn recording(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("misty-hearing-fake-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(name);
    std::fs::write(&path, name).unwrap();
    path
}

fn spec() -> HearingSpec {
    HearingSpec {
        family: HearingFamily::Whisper,
        dir: PathBuf::from("/models/whisper"),
        files: HashMap::from([("encoder".to_string(), "encoder.onnx".to_string())]),
    }
}

fn vad() -> VadSpec {
    VadSpec {
        model: PathBuf::from("/models/silero.onnx"),
    }
}

type Heard = Arc<Mutex<Vec<HearingEvent>>>;

fn listener() -> (Heard, impl Fn(HearingEvent) + Send + Sync + 'static) {
    let heard: Heard = Arc::default();
    let into = heard.clone();
    (heard, move |event| into.lock().unwrap().push(event))
}

fn taken(heard: &Heard) -> Vec<HearingEvent> {
    std::mem::take(&mut *heard.lock().unwrap())
}

fn without_a_helper_nothing_opens() {
    assert_eq!(
        Recognizer::open(&spec(), None).err(),
        Some(reason("failed"))
    );
    assert_eq!(decode_file(&recording("x.wav")), Err(reason("failed")));
    assert_eq!(resample(&[1.0, 2.0], 48_000), vec![1.0, 2.0]);
    use_worker(connect);
}

fn a_recognizer_opens_once_and_hears_samples() {
    let recognizer = Recognizer::open(&spec(), Some("en")).unwrap();
    let first = recognizer.recognize(&[0.0; 4], 2.0);
    let second = recognizer.recognize(&[0.0; 6], 3.0);
    assert!(first.text.starts_with("4 samples on "), "{}", first.text);
    assert_eq!(first.start, 2.0);
    let handle = first.text.rsplit(' ').next().unwrap();
    assert_eq!(second.text, format!("6 samples on {handle}"));
}

fn a_failed_recognition_is_an_empty_phrase_in_place() {
    let recognizer = Recognizer::open(&spec(), None).unwrap();
    let samples = vec![0.0; SAMPLE_RATE as usize / 2];
    let heard = recognizer.recognize(&samples, -1.0);
    assert_eq!(heard.text, "");
    assert_eq!(heard.start, -1.0);
    assert_eq!(heard.end, -0.5);
}

fn files_and_samples_come_back_as_phrases() {
    let recognizer = Recognizer::open(&spec(), None).unwrap();
    let phrases = recognize_file(&recognizer, &vad(), &recording("talk.wav")).unwrap();
    assert_eq!(phrases.len(), 2);
    assert!(phrases[0].text.starts_with("talk.wav on "));
    assert_eq!(
        recognize_file(&recognizer, &vad(), Path::new("/missing.wav")),
        Err(reason("file"))
    );
    assert_eq!(
        recognize_file(&recognizer, &vad(), &recording("odd.wav")),
        Err(reason("failed"))
    );
    let phrases = recognize_samples(&recognizer, &vad(), &[0.1; 3]).unwrap();
    assert!(phrases[0].text.starts_with("3 by "));
    assert!(phrases[0].text.ends_with("with /models/silero.onnx"));
}

fn decoding_a_file_returns_its_samples() {
    assert_eq!(
        decode_file(&recording("voice.wav")),
        Ok(vec![0.5, -0.5, 0.25])
    );
    assert_eq!(decode_file(&recording("odd.wav")), Err(reason("file")));
}

fn resampling_skips_the_helper_at_its_own_rate() {
    let samples = [1.0, 2.0, 3.0, 4.0];
    assert_eq!(resample(&samples, SAMPLE_RATE), samples.to_vec());
    assert_eq!(resample(&[], 48_000), Vec::<f32>::new());
    assert_eq!(resample(&samples, 32_000), vec![1.0, 3.0]);
    assert_eq!(resample(&samples, 1), samples.to_vec());
}

fn a_refused_model_is_its_error() {
    assert_eq!(
        Recognizer::open(&spec(), Some("refuse")).err(),
        Some(reason("model"))
    );
}

fn a_dropped_recognizer_is_forgotten() {
    let first = Recognizer::open(&spec(), None).unwrap();
    let handle = first.recognize(&[0.0], 0.0).text;
    let handle: u64 = handle.rsplit(' ').next().unwrap().parse().unwrap();
    drop(first);
    let second = Recognizer::open(&spec(), None).unwrap();
    let report = recognize_file(&second, &vad(), &recording("forgotten.wav")).unwrap();
    assert!(
        report[0].text.contains(&handle.to_string()),
        "{}",
        report[0].text
    );
}

fn hearing_routes_its_events_to_its_listener() {
    let recognizer = Arc::new(Recognizer::open(&spec(), None).unwrap());
    let (heard, notify) = listener();
    let hearing = Hearing::open(recognizer, vad(), notify);
    hearing.flush("mic");
    hearing.reset("mic");
    assert!(taken(&heard).is_empty());
    hearing.push("mic", &[0.0; 5]).unwrap();
    hearing.push("ana", &[0.0; 2]).unwrap();
    assert_eq!(hearing.inputs(), vec!["ana".to_string(), "mic".to_string()]);
    let events = taken(&heard);
    assert_eq!(events.len(), 4);
    assert_eq!(
        events[0],
        HearingEvent::Started {
            input: "mic".into()
        }
    );
    assert!(matches!(
        &events[1],
        HearingEvent::Heard { input, phrase } if input == "mic" && phrase.text == "5 pushed"
    ));
    hearing.flush("mic");
    assert_eq!(
        taken(&heard),
        vec![HearingEvent::Stopped {
            input: "mic".into()
        }]
    );
    hearing.reset("ana");
    hearing.remove("ana");
    assert_eq!(hearing.inputs(), vec!["mic".to_string()]);
    hearing.close();
    assert_eq!(taken(&heard), vec![HearingEvent::Closed]);
    assert!(hearing.inputs().is_empty());
    hearing.close();
    assert!(taken(&heard).is_empty());
}

fn a_closed_hearing_takes_nothing_more() {
    let recognizer = Arc::new(Recognizer::open(&spec(), None).unwrap());
    let (heard, notify) = listener();
    let hearing = Hearing::open(recognizer, vad(), notify);
    hearing.close();
    assert_eq!(taken(&heard), vec![HearingEvent::Closed]);
    assert_eq!(hearing.push("mic", &[0.0]), Ok(()));
    assert!(hearing.inputs().is_empty());
    drop(hearing);
    assert!(taken(&heard).is_empty());
}

fn a_helper_that_stops_fails_its_calls_and_starts_again() {
    let recognizer = Recognizer::open(&spec(), None).unwrap();
    let before = recognizer.recognize(&[0.0], 0.0).text;
    assert_eq!(decode_file(&recording("crash.wav")), Err(reason("failed")));
    let after = recognizer.recognize(&[0.0], 0.0).text;
    assert!(after.starts_with("1 samples on "), "{after}");
    assert_eq!(
        decode_file(&recording("voice.wav")),
        Ok(vec![0.5, -0.5, 0.25])
    );
    assert!(!before.is_empty());
}

fn a_helper_that_stops_while_closing_still_closes() {
    let recognizer = Arc::new(Recognizer::open(&spec(), None).unwrap());
    let (heard, notify) = listener();
    let hearing = Hearing::open(recognizer.clone(), vad(), notify);
    hearing.push("die", &[0.0]).unwrap();
    taken(&heard);
    hearing.close();
    assert_eq!(taken(&heard), vec![HearingEvent::Closed]);
    assert_eq!(
        decode_file(&recording("voice.wav")),
        Ok(vec![0.5, -0.5, 0.25])
    );
    let again = recognizer.recognize(&[0.0; 3], 0.0).text;
    assert!(again.starts_with("3 samples on "), "{again}");
}
