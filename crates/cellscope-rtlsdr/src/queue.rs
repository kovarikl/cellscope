//! The bounded path of raw samples from the USB thread to the reader.
//!
//! A fixed pool of buffers circulates between two channels, so memory is
//! bounded and nothing is allocated while streaming. The USB thread never
//! waits: when the reader has fallen behind and no buffer is free, the
//! incoming transfer is dropped and counted, and the next delivered buffer
//! carries the size of the gap.

use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TryRecvError, sync_channel};
use std::time::{Duration, Instant};

use cellscope_sdr::sample::decode_cu8;
use cellscope_sdr::{Discontinuity, ReadInfo, Sample};

/// Bytes per complex `cu8` sample.
const SAMPLE_BYTES: usize = 2;

/// One USB transfer.
struct Block {
    bytes: Vec<u8>,
    /// Samples dropped between the previous block and this one.
    lost_before: u64,
}

/// The USB thread's end.
pub(crate) struct Producer {
    full: SyncSender<Block>,
    free: Receiver<Vec<u8>>,
    lost: u64,
}

/// The reader's end.
pub(crate) struct Consumer {
    full: Receiver<Block>,
    free: SyncSender<Vec<u8>>,
    /// The block being read, and how many of its bytes are used up.
    current: Option<(Block, usize)>,
    position: u64,
}

/// Why a read returned nothing.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Empty {
    Timeout,
    /// The producer is gone and everything it sent has been read.
    Closed,
}

/// Creates a queue of `buffers` buffers of `buffer_bytes` bytes.
pub(crate) fn queue(buffers: usize, buffer_bytes: usize) -> (Producer, Consumer) {
    let (full_tx, full_rx) = sync_channel(buffers);
    let (free_tx, free_rx) = sync_channel(buffers);
    for _ in 0..buffers {
        // Cannot fail: the channel has room for every buffer.
        let _ = free_tx.try_send(Vec::with_capacity(buffer_bytes));
    }
    (
        Producer {
            full: full_tx,
            free: free_rx,
            lost: 0,
        },
        Consumer {
            full: full_rx,
            free: free_tx,
            current: None,
            position: 0,
        },
    )
}

impl Producer {
    /// Queues a transfer of whole samples, or drops and counts it. Never
    /// blocks.
    pub(crate) fn push(&mut self, bytes: &[u8]) {
        let samples = (bytes.len() / SAMPLE_BYTES) as u64;
        let Ok(mut buffer) = self.free.try_recv() else {
            self.lost += samples;
            return;
        };
        buffer.clear();
        buffer.extend_from_slice(bytes);
        let block = Block {
            bytes: buffer,
            lost_before: self.lost,
        };
        // Cannot be full, because there are no more buffers than slots. If
        // the reader is gone, the loss does not matter either.
        if self.full.try_send(block).is_ok() {
            self.lost = 0;
        }
    }
}

impl Consumer {
    /// Implements the contract of `IqSource::read` on the queue.
    pub(crate) fn read(
        &mut self,
        buf: &mut [Sample],
        timeout: Duration,
    ) -> Result<ReadInfo, Empty> {
        let deadline = Instant::now().checked_add(timeout);
        let mut info = ReadInfo {
            samples: 0,
            first_sample: self.position,
            discontinuity: None,
        };
        while info.samples < buf.len() {
            let (block, used) = match &mut self.current {
                Some(current) => current,
                None => match self.next_block(deadline) {
                    Ok(block) => self.current.insert((block, 0)),
                    Err(_) if info.samples > 0 => break,
                    Err(empty) => return Err(empty),
                },
            };
            if block.lost_before > 0 {
                if info.samples > 0 {
                    // Deliver what precedes the gap; report it next time.
                    break;
                }
                info.first_sample += block.lost_before;
                info.discontinuity = Some(Discontinuity {
                    lost_samples: Some(block.lost_before),
                });
                block.lost_before = 0;
            }
            let n = decode_cu8(&block.bytes[*used..], &mut buf[info.samples..]);
            info.samples += n;
            *used += n * SAMPLE_BYTES;
            if block.bytes.len() - *used < SAMPLE_BYTES
                && let Some((block, _)) = self.current.take()
            {
                // Fails only if the producer is gone.
                let _ = self.free.try_send(block.bytes);
            }
        }
        self.position = info.end_sample();
        Ok(info)
    }

    /// Waits until `deadline`, or without limit if it is not representable.
    fn next_block(&self, deadline: Option<Instant>) -> Result<Block, Empty> {
        // Queued blocks are delivered even if the deadline has passed.
        match self.full.try_recv() {
            Ok(block) => return Ok(block),
            Err(TryRecvError::Disconnected) => return Err(Empty::Closed),
            Err(TryRecvError::Empty) => {}
        }
        let Some(deadline) = deadline else {
            return self.full.recv().map_err(|_| Empty::Closed);
        };
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Empty::Timeout);
        }
        self.full.recv_timeout(left).map_err(|e| match e {
            RecvTimeoutError::Timeout => Empty::Timeout,
            RecvTimeoutError::Disconnected => Empty::Closed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cellscope_sdr::sample::to_cu8;
    use std::thread;

    const SHORT: Duration = Duration::from_millis(20);

    /// `samples` samples whose bytes count up from the stream position, like
    /// the RTL2832U test mode.
    fn counter(first_sample: usize, samples: usize) -> Vec<u8> {
        (first_sample * 2..(first_sample + samples) * 2)
            .map(|n| u8::try_from(n % 256).unwrap())
            .collect()
    }

    fn assert_counts(info: &ReadInfo, buf: &[Sample]) {
        let first = usize::try_from(info.first_sample).unwrap();
        let bytes: Vec<u8> = buf[..info.samples]
            .iter()
            .flat_map(|s| to_cu8(*s))
            .collect();
        assert_eq!(bytes, counter(first, info.samples));
    }

    #[test]
    fn reads_span_and_split_transfers() {
        let (mut producer, mut consumer) = queue(4, 200);
        producer.push(&counter(0, 100));
        producer.push(&counter(100, 100));
        let mut buf = [Sample::default(); 150];
        for (samples, first_sample) in [(150, 0), (50, 150)] {
            let info = consumer.read(&mut buf, SHORT).unwrap();
            assert_eq!((info.samples, info.first_sample), (samples, first_sample));
            assert_eq!(info.discontinuity, None);
            assert_counts(&info, &buf);
        }
        assert_eq!(consumer.read(&mut buf, SHORT), Err(Empty::Timeout));
        assert_eq!(consumer.read(&mut buf, Duration::ZERO), Err(Empty::Timeout));
        drop(producer);
        assert_eq!(consumer.read(&mut buf, SHORT), Err(Empty::Closed));
    }

    #[test]
    fn overruns_are_counted_and_placed_exactly() {
        let (mut producer, mut consumer) = queue(2, 20);
        // Two of five transfers fit; three are lost.
        for i in 0..5 {
            producer.push(&counter(i * 10, 10));
        }
        let mut buf = [Sample::default(); 5];
        let info = consumer.read(&mut buf, SHORT).unwrap();
        assert_eq!((info.samples, info.first_sample), (5, 0));
        // The first buffer is still in use, so this transfer is lost too.
        producer.push(&counter(50, 10));
        consumer.read(&mut buf, SHORT).unwrap();
        producer.push(&counter(60, 10));

        // The gap ends the read even though the buffer has room.
        let mut buf = [Sample::default(); 100];
        let before = consumer.read(&mut buf, SHORT).unwrap();
        assert_eq!((before.samples, before.first_sample), (10, 10));
        assert_eq!(before.discontinuity, None);
        assert_counts(&before, &buf);
        let after = consumer.read(&mut buf, SHORT).unwrap();
        assert_eq!((after.samples, after.first_sample), (10, 60));
        assert_eq!(after.discontinuity.unwrap().lost_samples, Some(40));
        assert_counts(&after, &buf);
    }

    #[test]
    fn queued_samples_survive_the_end_of_the_producer() {
        let (mut producer, mut consumer) = queue(4, 20);
        producer.push(&counter(0, 10));
        drop(producer);
        let mut buf = [Sample::default(); 64];
        assert_eq!(consumer.read(&mut buf, SHORT).unwrap().samples, 10);
        assert_eq!(consumer.read(&mut buf, SHORT), Err(Empty::Closed));
    }

    #[test]
    fn a_waiting_read_wakes_up_and_an_idle_one_times_out() {
        let (mut producer, mut consumer) = queue(4, 20);
        let mut buf = [Sample::default(); 64];
        let begin = Instant::now();
        assert_eq!(consumer.read(&mut buf, SHORT), Err(Empty::Timeout));
        assert!(begin.elapsed() >= SHORT);
        thread::scope(|scope| {
            scope.spawn(move || {
                thread::sleep(SHORT);
                producer.push(&counter(0, 10));
            });
            // Returns early because the producer hangs up after one transfer.
            let info = consumer.read(&mut buf, Duration::from_secs(10)).unwrap();
            assert_eq!(info.samples, 10);
        });
        assert!(begin.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn no_sample_is_misplaced_under_concurrent_overruns() {
        const TRANSFERS: usize = 3000;
        let (mut producer, mut consumer) = queue(3, 128);
        thread::scope(|scope| {
            scope.spawn(move || {
                for i in 0..TRANSFERS {
                    producer.push(&counter(i * 64, 64));
                    if i % 64 == 0 {
                        thread::sleep(Duration::from_micros(200));
                    }
                }
            });
            let mut buf = [Sample::default(); 50];
            let (mut received, mut lost) = (0, 0);
            while let Ok(info) = consumer.read(&mut buf, Duration::from_secs(10)) {
                let gap = info.discontinuity.map_or(0, |d| d.lost_samples.unwrap());
                assert_eq!(info.first_sample, received + lost + gap);
                assert_counts(&info, &buf);
                lost += gap;
                received += info.samples as u64;
            }
            // Transfers lost at the very end are not followed by a block.
            assert!(received + lost <= (TRANSFERS * 64) as u64);
            assert!(received >= 3 * 64);
        });
    }
}
