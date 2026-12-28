mod memory;

use crate::suppression::Suppressions;

use pysculpt::{MAX_SOURCE_BYTES, ModuleCategory, ProcessingError, Scope};
use std::{
    io::{self, BufRead, BufReader, BufWriter, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

pub(crate) const ARGUMENT: &str = "--internal-parse-worker";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const REQUESTS_PER_WORKER: usize = 128;
const MAX_RESPONSE_BYTES: u64 = 256 * 1024 * 1024;
type Analysis = Result<(Scope<ModuleCategory>, Suppressions), ProcessingError>;

struct Request {
    module_name: String,
    source: Vec<u8>,
}

type Response = (Analysis, Vec<u8>);

pub(crate) fn run() -> io::Result<()> {
    let _memory_limit = memory::limit()?;
    let mut input = BufReader::new(io::stdin().lock());
    let mut output = BufWriter::new(io::stdout().lock());
    while !input.fill_buf()?.is_empty() {
        let path = read_field(&mut input, 128 * 1024)?;
        let source = read_field(&mut input, MAX_SOURCE_BYTES)?;
        let mut suppressions = Suppressions::default();
        let result = pysculpt::analyze_with_comments(
            &String::from_utf8_lossy(&path),
            &source,
            |source, range, header| suppressions.add_comment(source, range, header),
        )
        .map(|scope| (scope, suppressions));
        serde_json::to_writer(&mut output, &result)?;
        output.flush()?;
    }
    Ok(())
}

fn read_field(input: &mut impl Read, max_len: usize) -> io::Result<Vec<u8>> {
    let mut length = [0; 4];
    input.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > max_len {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Parser request is too large",
        ));
    }
    let mut bytes = vec![0; length];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

#[derive(Default)]
pub(crate) struct Parser {
    worker: Option<Worker>,
}

impl Parser {
    pub(crate) fn analyze(&mut self, path: &Path, source: Vec<u8>) -> io::Result<Response> {
        let start = Instant::now();
        let mut worker = match self.worker.take() {
            Some(worker) => worker,
            None => Worker::spawn(Command::new(std::env::current_exe()?).arg(ARGUMENT))?,
        };
        let request = Request {
            module_name: path.to_string_lossy().into_owned(),
            source,
        };
        let response = worker.exchange(request, REQUEST_TIMEOUT.saturating_sub(start.elapsed()));
        if response.is_ok() && worker.remaining > 0 {
            self.worker = Some(worker);
        }
        response
    }
}

struct Worker {
    child: Child,
    requests: Sender<Request>,
    responses: Receiver<io::Result<Response>>,
    remaining: usize,
}

impl Worker {
    fn spawn(command: &mut Command) -> io::Result<Self> {
        let child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (requests, pending) = mpsc::channel::<Request>();
        let (completed, responses) = mpsc::channel();
        let mut worker = Self {
            child,
            requests,
            responses,
            remaining: REQUESTS_PER_WORKER,
        };
        let mut input = worker
            .child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("Missing parser stdin"))?;
        let output = worker
            .child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("Missing parser stdout"))?;

        // Keep both pipe operations off the checking thread so the deadline covers writes and reads.
        thread::Builder::new()
            .name("parser-io".into())
            .spawn(move || {
                let mut output = BufReader::new(output);
                for Request {
                    module_name,
                    source,
                } in pending
                {
                    let response = (|| {
                        for field in [module_name.as_bytes(), source.as_slice()] {
                            let length = u32::try_from(field.len()).map_err(io::Error::other)?;
                            input.write_all(&length.to_le_bytes())?;
                            input.write_all(field)?;
                        }
                        // JSON objects give us a message boundary without waiting for EOF
                        // or buffering the entire serialized scope.
                        let limited = (&mut output).take(MAX_RESPONSE_BYTES);
                        let analysis = serde_json::Deserializer::from_reader(limited)
                            .into_iter::<Analysis>()
                            .next()
                            .transpose()?
                            .ok_or_else(|| {
                                io::Error::new(io::ErrorKind::UnexpectedEof, "No parser response")
                            })?;
                        Ok((analysis, source))
                    })();
                    let failed = response.is_err();
                    if completed.send(response).is_err() || failed {
                        break;
                    }
                }
            })?;
        Ok(worker)
    }

    fn exchange(&mut self, request: Request, timeout: Duration) -> io::Result<Response> {
        let worker_failure = |details: &dyn std::fmt::Display| {
            io::Error::other(format!(
                "Parser worker failed (memory budget: {} MiB): {details}",
                memory::BUDGET_MIB,
            ))
        };
        self.requests
            .send(request)
            .map_err(|error| worker_failure(&error))?;
        let response = match self.responses.recv_timeout(timeout) {
            Ok(response) => response.map_err(|error| worker_failure(&error)),
            Err(RecvTimeoutError::Disconnected) => Err(worker_failure(&"connection closed")),
            Err(RecvTimeoutError::Timeout) => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "Parser worker exceeded the {} second deadline",
                    REQUEST_TIMEOUT.as_secs(),
                ),
            )),
        };
        self.remaining -= 1;
        response
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use rustix::{
        io::Errno,
        process::{Pid, test_kill_process},
    };

    #[test]
    fn deadline_covers_a_worker_that_never_reads_its_input() {
        let mut worker = Worker::spawn(Command::new("sleep").arg("60")).unwrap();
        let pid = Pid::from_child(&worker.child);
        let request = Request {
            module_name: "test.py".into(),
            source: vec![b' '; MAX_SOURCE_BYTES],
        };
        let error = worker
            .exchange(request, Duration::from_millis(50))
            .unwrap_err();
        drop(worker);
        assert_eq!(
            (error.kind(), test_kill_process(pid)),
            (io::ErrorKind::TimedOut, Err(Errno::SRCH)),
        );
    }

    #[test]
    fn request_fields_accept_exact_limit_and_reject_truncation_or_overflow() {
        for length in [7u32, 8, 9] {
            let mut input = length.to_le_bytes().to_vec();
            input.extend(std::iter::repeat_n(b'x', length as usize));
            let result = read_field(&mut input.as_slice(), 8);
            if length <= 8 {
                assert_eq!(result.unwrap(), vec![b'x'; length as usize]);
            } else {
                assert_eq!(result.unwrap_err().kind(), io::ErrorKind::InvalidData);
            }
        }
        let mut input = 8u32.to_le_bytes().to_vec();
        input.extend_from_slice(b"short");
        assert_eq!(
            read_field(&mut input.as_slice(), 8).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }

    #[test]
    fn invalid_response_closes_the_protocol_instead_of_reusing_a_damaged_stream() {
        let mut worker =
            Worker::spawn(Command::new("sh").args(["-c", "printf 'invalid'; exec sleep 60"]))
                .unwrap();
        let request = Request {
            module_name: "test.py".into(),
            source: Vec::new(),
        };
        let error = worker
            .exchange(request, Duration::from_secs(2))
            .unwrap_err();
        assert!(error.to_string().contains("Parser worker failed"));
        assert!(matches!(
            worker.responses.recv_timeout(Duration::from_secs(2)),
            Err(RecvTimeoutError::Disconnected)
        ));
    }

    #[test]
    fn successful_exchange_consumes_one_worker_request() {
        let analysis =
            pysculpt::analyze("test.py", b"").map(|scope| (scope, Suppressions::default()));
        let response = serde_json::to_string(&analysis).unwrap();
        let mut worker = Worker::spawn(Command::new("sh").args([
            "-c",
            "printf '%s' \"$1\"; exec sleep 60",
            "worker-fixture",
            &response,
        ]))
        .unwrap();
        let (analysis, bytes) = worker
            .exchange(
                Request {
                    module_name: "test.py".into(),
                    source: Vec::new(),
                },
                Duration::from_secs(2),
            )
            .unwrap();
        assert!(analysis.unwrap().0.elements.is_empty());
        assert!(bytes.is_empty());
        assert_eq!(worker.remaining, 127);
    }
}
