//! The worker confines itself on Linux. On macOS and Windows Misty starts it inside a sandbox instead.
#![cfg(target_os = "linux")]
#![allow(clippy::disallowed_methods, clippy::disallowed_types)]

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::sync::Arc;

use protocol::worker::{Link, Priority, Service};

struct Worker {
    link: Arc<Link>,
    process: std::process::Child,
}

impl Worker {
    fn start() -> Self {
        let mut process = Command::new(env!("CARGO_BIN_EXE_misty-agents"))
            .arg("worker")
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = process.stdin.take().unwrap();
        let output = process.stdout.take().unwrap();
        Self {
            link: Link::new(input, output, || {}).unwrap(),
            process,
        }
    }

    fn ask(&self, service: Service, priority: Priority, input: &[u8]) -> Vec<u8> {
        let (mut reader, mut writer) = self.link.open(service, priority).unwrap();
        writer.write_all(input).unwrap();
        writer.finish().unwrap();
        let mut answer = Vec::new();
        reader.read_to_end(&mut answer).unwrap();
        answer
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.link.stop();
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn pdf(text: &str) -> String {
    let stream = format!("BT /F1 12 Tf 72 720 Td ({text}) Tj ET");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_owned(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()),
    ];
    let mut pdf = "%PDF-1.4\n".to_owned();
    let mut table = "0000000000 65535 f \n".to_owned();
    for (index, object) in objects.iter().enumerate() {
        table.push_str(&format!("{:010} 00000 n \n", pdf.len()));
        pdf.push_str(&format!("{} 0 obj\n{object}\nendobj\n", index + 1));
    }
    let start = pdf.len();
    pdf.push_str(&format!(
        "xref\n0 6\n{table}trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n"
    ));
    pdf
}

#[test]
fn the_worker_cannot_reach_files_the_network_or_programs() {
    let folder = tempfile::tempdir().unwrap();
    let secret = folder.path().join("secret");
    std::fs::write(&secret, "x").unwrap();
    let made = folder.path().join("made");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let worker = Worker::start();
    for (what, argument) in [
        ("read", secret.display().to_string()),
        ("read", "/proc/self/environ".to_owned()),
        ("list", "/".to_owned()),
        ("write", made.display().to_string()),
        ("connect", listener.local_addr().unwrap().to_string()),
        ("resolve", "localhost".to_owned()),
        ("run", "/bin/true".to_owned()),
    ] {
        let answer = worker.ask(
            Service::ReadPage,
            Priority::Normal,
            format!("probe {what} {argument}").as_bytes(),
        );
        assert_eq!(
            String::from_utf8_lossy(&answer),
            "refused",
            "{what} {argument}"
        );
    }
    assert!(!made.exists());
}

#[test]
fn the_confined_worker_still_reads_pages_and_documents() {
    let worker = Worker::start();
    let page = documents::page::protocol::encode_request(
        "<html><head><title>Notes</title></head><body><article><p>Hello from a page</p></article></body></html>",
        "text/html",
        "",
        10_000,
    )
    .unwrap();
    std::thread::scope(|scope| {
        for priority in [
            Priority::Interactive,
            Priority::Normal,
            Priority::Background,
        ] {
            let (worker, page) = (&worker, &page);
            scope.spawn(move || {
                let answer = worker.ask(Service::ReadPage, priority, page);
                assert!(String::from_utf8_lossy(&answer).contains("Hello from a page"));
            });
        }
        for (name, extension, bytes) in [
            ("Plan.pdf", "pdf", pdf("Hello from Library")),
            (
                "Totals.csv",
                "csv",
                "name,total\nHello from Library,10\n".to_owned(),
            ),
        ] {
            let worker = &worker;
            scope.spawn(move || {
                let request = serde_json::json!({
                    "protocol": documents::worker::PROTOCOL_VERSION, "displayName": name,
                    "extension": extension, "operation": "document",
                })
                .to_string();
                let mut input = (request.len() as u32).to_le_bytes().to_vec();
                input.extend_from_slice(request.as_bytes());
                input.extend_from_slice(bytes.as_bytes());
                let answer = worker.ask(Service::ReadDocument, Priority::Background, &input);
                let answer = String::from_utf8_lossy(&answer);
                assert!(answer.contains("Hello from Library"), "{name}: {answer}");
            });
        }
    });
}
