//! The [`IqSource`] contract as executable checks.
//!
//! Every implementation runs [`check`] in its tests. The checks return an
//! error instead of panicking so that the suite itself can be tested against
//! deliberately broken sources.

use core::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::config::StreamConfig;
use crate::error::SourceError;
use crate::sample::Sample;
use crate::source::{Discontinuity, IqSource, READ_OVERHEAD, ReadInfo};

/// What the suite needs to know about the source under test.
#[derive(Debug, Clone)]
pub struct Profile {
    /// A configuration the source accepts.
    pub config: StreamConfig,
    /// Samples per stream including known losses, or `None` if endless.
    pub length: Option<u64>,
    /// Whether every start delivers identical samples.
    pub repeatable: bool,
    /// Timeout for reads that are expected to deliver samples.
    pub read_timeout: Duration,
    /// Longest time `stop` may take.
    pub stop_limit: Duration,
}

impl Profile {
    /// A profile for a finite, repeatable source such as a recording.
    #[must_use]
    pub const fn finite(config: StreamConfig, length: u64) -> Self {
        Self {
            config,
            length: Some(length),
            repeatable: true,
            read_timeout: Duration::from_millis(100),
            stop_limit: READ_OVERHEAD,
        }
    }
}

/// A violated requirement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation(String);

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Violation {}

type Check<T = ()> = Result<T, Violation>;

fn ensure(condition: bool, message: impl FnOnce() -> String) -> Check {
    if condition {
        Ok(())
    } else {
        Err(Violation(message()))
    }
}

fn done<T>(what: &str, result: Result<T, SourceError>) -> Check<T> {
    result.map_err(|e| Violation(format!("{what} failed: {e}")))
}

fn rejected<T>(what: &str, result: Result<T, SourceError>) -> Check {
    match result {
        Err(SourceError::InvalidState(_)) => Ok(()),
        Err(e) => Err(Violation(format!(
            "{what}: expected InvalidState, got: {e}"
        ))),
        Ok(_) => Err(Violation(format!("{what}: expected InvalidState, got Ok"))),
    }
}

/// Runs all checks on a freshly created, not yet configured source and leaves
/// it stopped.
///
/// # Errors
///
/// The first [`Violation`] found.
pub fn check(source: &mut dyn IqSource, profile: &Profile) -> Check {
    lifecycle_before_start(source, profile)?;
    lifecycle_while_running(source, profile)?;
    let first = stream(source, profile)?;
    let second = stream(source, profile)?;
    if profile.repeatable {
        ensure(first == second, || {
            "a restarted stream delivered different samples".to_owned()
        })?;
    }
    cancellation(source, profile)
}

fn lifecycle_before_start(source: &mut dyn IqSource, profile: &Profile) -> Check {
    let mut buf = [Sample::default(); 16];
    rejected(
        "read before configure",
        source.read(&mut buf, Duration::ZERO),
    )?;
    rejected("start before configure", source.start())?;
    done("stop before start", source.stop())?;

    done("configure", source.configure(&profile.config))?;
    let mut unsupported = profile.config.clone();
    unsupported.sample_rate_hz = 0;
    match source.configure(&unsupported) {
        Err(SourceError::Config(_)) => {}
        other => {
            return Err(Violation(format!(
                "a sample rate of 0 must be a Config error, got {other:?}"
            )));
        }
    }
    rejected("read before start", source.read(&mut buf, Duration::ZERO))
}

/// Starts without configuring again: a rejected request must have left the
/// previous configuration in effect.
fn lifecycle_while_running(source: &mut dyn IqSource, profile: &Profile) -> Check {
    done("start", source.start())?;
    rejected("start while running", source.start())?;
    rejected("configure while running", source.configure(&profile.config))?;
    let empty = done(
        "read into an empty buffer",
        source.read(&mut [], Duration::ZERO),
    )?;
    ensure(empty.samples == 0, || {
        format!(
            "a read into an empty buffer returned {} samples",
            empty.samples
        )
    })?;
    let mut buf = [Sample::default(); 16];
    stop(source, profile)?;
    done("second stop", source.stop())?;
    rejected("read after stop", source.read(&mut buf, Duration::ZERO))
}

fn stop(source: &mut dyn IqSource, profile: &Profile) -> Check {
    let begin = Instant::now();
    done("stop", source.stop())?;
    let elapsed = begin.elapsed();
    ensure(elapsed <= profile.stop_limit, || {
        format!("stop took {elapsed:?}, limit {:?}", profile.stop_limit)
    })
}

/// Reads and checks everything that must hold for any single read. `None`
/// means that no sample arrived in time.
fn timed_read(
    source: &mut dyn IqSource,
    buf: &mut [Sample],
    timeout: Duration,
    position: u64,
) -> Check<Option<ReadInfo>> {
    let begin = Instant::now();
    let result = source.read(buf, timeout);
    let elapsed = begin.elapsed();
    ensure(elapsed <= timeout + READ_OVERHEAD, || {
        format!("a read with timeout {timeout:?} took {elapsed:?}")
    })?;
    let info = match result {
        Ok(info) => info,
        Err(SourceError::Timeout) => return Ok(None),
        Err(e) => return Err(Violation(format!("read at sample {position} failed: {e}"))),
    };
    ensure(info.samples > 0 && info.samples <= buf.len(), || {
        format!("read returned {} of {} samples", info.samples, buf.len())
    })?;
    let lost = match info.discontinuity {
        None | Some(Discontinuity { lost_samples: None }) => 0,
        Some(Discontinuity {
            lost_samples: Some(lost),
        }) => lost,
    };
    ensure(info.first_sample == position + lost, || {
        format!("expected first sample {position} + {lost} lost, got {info:?}")
    })?;
    let finite = buf[..info.samples]
        .iter()
        .all(|s| s.re.is_finite() && s.im.is_finite());
    ensure(finite, || {
        format!("non-finite sample in the read at {position}")
    })?;
    Ok(Some(info))
}

/// Reads one stream with varying buffer sizes: to its end if finite, else for
/// a while. Returns the samples.
fn stream(source: &mut dyn IqSource, profile: &Profile) -> Check<Vec<Sample>> {
    /// Reads of an endless stream; enough to cycle through all sizes.
    const ENDLESS_READS: usize = 20;
    /// Bounds the number of timeouts in a row on a source that has stalled.
    const MAX_TIMEOUTS: u32 = 20;

    done("start", source.start())?;
    let mut buf = vec![Sample::default(); 16_384];
    let mut samples = Vec::new();
    let mut position = 0;
    let mut timeouts = 0;
    let sizes = [1, 7, 4096, 1000, 16_384].into_iter().cycle();
    for (reads, size) in sizes.enumerate() {
        let at_end = match profile.length {
            Some(length) => position >= length,
            None => reads >= ENDLESS_READS,
        };
        if at_end {
            break;
        }
        // Every fourth read polls: it may time out but must not block.
        let timeout = if reads % 4 == 3 {
            Duration::ZERO
        } else {
            profile.read_timeout
        };
        if let Some(info) = timed_read(source, &mut buf[..size], timeout, position)? {
            samples.extend_from_slice(&buf[..info.samples]);
            position = info.end_sample();
            timeouts = 0;
        } else {
            timeouts += 1;
            ensure(timeouts <= MAX_TIMEOUTS, || {
                format!("no samples after {position}")
            })?;
        }
    }
    if let Some(length) = profile.length {
        ensure(position == length, || {
            format!("the stream has {position} samples, expected {length}")
        })?;
        for _ in 0..2 {
            match source.read(&mut buf, profile.read_timeout) {
                Err(SourceError::EndOfStream) => {}
                other => {
                    return Err(Violation(format!(
                        "expected EndOfStream after {length} samples, got {other:?}"
                    )));
                }
            }
        }
    }
    stop(source, profile)?;
    Ok(samples)
}

/// Another thread raises a cancel flag while this one reads in a loop, as an
/// acquisition thread does. The flag must be acted on within one read bound.
fn cancellation(source: &mut dyn IqSource, profile: &Profile) -> Check {
    done("start", source.start())?;
    let cancel = AtomicBool::new(false);
    let mut buf = vec![Sample::default(); 4096];
    let (outcome, latency) = thread::scope(|scope| {
        let canceller = scope.spawn(|| {
            thread::sleep(Duration::from_millis(30));
            let raised = Instant::now();
            cancel.store(true, Ordering::Release);
            raised
        });
        let mut outcome = Ok(());
        while !cancel.load(Ordering::Acquire) {
            match source.read(&mut buf, profile.read_timeout) {
                Ok(_) | Err(SourceError::Timeout) => {}
                // A finite source may finish first; keep waiting for the flag.
                Err(SourceError::EndOfStream) => thread::yield_now(),
                Err(e) => {
                    outcome = Err(Violation(format!("read failed: {e}")));
                    break;
                }
            }
        }
        let left_loop = Instant::now();
        (
            outcome,
            canceller
                .join()
                .map(|raised| left_loop.saturating_duration_since(raised)),
        )
    });
    outcome?;
    let latency = latency.map_err(|_| Violation("the cancelling thread panicked".to_owned()))?;
    let limit = profile.read_timeout + READ_OVERHEAD;
    ensure(latency <= limit, || {
        format!("cancellation took {latency:?}, limit {limit:?}")
    })?;
    stop(source, profile)
}
