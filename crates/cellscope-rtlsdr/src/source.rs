//! Device enumeration and the RTL-SDR [`IqSource`].

use std::thread::{self, JoinHandle};
use std::time::Duration;

use cellscope_core::{Frequency, FrequencyRange};
use cellscope_sdr::{
    AppliedConfig, Gain, GainCapabilities, GainSetting, IqSource, ReadInfo, Sample, SampleFormat,
    SourceCapabilities, SourceError, StreamConfig, TuningCapabilities,
};
use rtl_sdr_rs::error::{RtlsdrError, UsbErrorKind};
use rtl_sdr_rs::{BlogModel, CancelHandle, DeviceId, RtlSdr, TunerGain};

use crate::queue::{Consumer, Empty, queue};

/// Bytes per USB transfer: 16384 samples, 6.8 ms at 2.4 MS/s.
const TRANSFER_BYTES: usize = 32 * 1024;
/// Transfers queued with the USB host controller. They bridge scheduling
/// delays of the USB thread: 0.2 s at 2.4 MS/s.
const TRANSFERS_IN_FLIGHT: usize = 32;
/// Transfers buffered for the reader: 4 MiB, 0.9 s at 2.4 MS/s.
const QUEUED_TRANSFERS: usize = 128;

/// Crystal frequency of the RTL2832U.
const CRYSTAL_HZ: u32 = 28_800_000;
/// Limits of the correction. The driver computes `ppm * 2^24` in 32 bits,
/// which overflows from 128 ppm on; a working crystal is far below 100.
const MAX_CORRECTION_PPM: i32 = 100;

/// An attached RTL-SDR receiver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// Position in the enumeration, for [`RtlSdrSource::open`]. Changes when
    /// devices are attached or removed.
    pub index: usize,
    /// USB manufacturer string, e.g. `RTLSDRBlog`.
    pub manufacturer: String,
    /// USB product string, e.g. `Blog V4`.
    pub product: String,
    /// USB serial number. Not unique: many devices ship with `00000001`.
    pub serial: String,
}

/// Lists the attached RTL-SDR receivers without opening them.
///
/// # Errors
///
/// [`SourceError::Unavailable`] if USB devices cannot be listed.
pub fn devices() -> Result<Vec<DeviceInfo>, SourceError> {
    let devices = RtlSdr::list_devices().map_err(unavailable)?;
    Ok(devices
        .into_iter()
        .map(|d| DeviceInfo {
            index: d.index,
            manufacturer: d.manufacturer,
            product: d.product,
            serial: d.serial,
        })
        .collect())
}

/// An RTL-SDR receiver.
///
/// A dedicated thread moves samples from USB into a bounded queue. If the
/// reader falls behind by more than the queue holds (about 2 million
/// samples), whole transfers are dropped and reported as a
/// [`Discontinuity`](cellscope_sdr::Discontinuity) of known size.
///
/// # Limitations
///
/// - Losses inside the receiver or the USB stack are invisible: the hardware
///   does not report them. [`Self::set_test_mode`] can measure them.
/// - The applied centre frequency is the requested one. The driver computes
///   its synthesiser setting in whole kilohertz and does not report the
///   remaining error, nor a synthesiser that fails to lock.
/// - A stream begins one transfer (16384 samples) after the start, because the
///   receiver first delivers stale samples. Whether the tuner has settled by
///   then is not checked.
pub struct RtlSdrSource {
    capabilities: SourceCapabilities,
    state: State,
    configured: bool,
}

enum State {
    Stopped(RtlSdr),
    Running(Stream),
    /// The device is gone, and why.
    Lost(String),
}

/// A running stream. The thread owns the device and hands it back at its end.
struct Stream {
    worker: JoinHandle<(RtlSdr, Result<(), RtlsdrError>)>,
    cancel: CancelHandle,
    samples: Consumer,
}

impl RtlSdrSource {
    /// Opens a receiver by its index in [`devices`].
    ///
    /// # Errors
    ///
    /// [`SourceError::Unavailable`] if it is absent, in use by another
    /// program, or not accessible to this user.
    pub fn open(index: usize) -> Result<Self, SourceError> {
        let device = RtlSdr::open(DeviceId::Index(index)).map_err(unavailable)?;
        let gains = device.get_tuner_gains().map_err(unavailable)?;
        Ok(Self {
            capabilities: SourceCapabilities {
                tuning: tuning(device.blog_model()),
                sample_rates_hz: vec![225_001..=300_000, 900_001..=3_200_000],
                gain: GainCapabilities::new(
                    gains.into_iter().map(Gain::from_tenths_db).collect(),
                    true,
                ),
                native_format: SampleFormat::Cu8,
                correction_ppm: Some(-MAX_CORRECTION_PPM..=MAX_CORRECTION_PPM),
            },
            state: State::Stopped(device),
            configured: false,
        })
    }

    /// Replaces the received signal by the RTL2832U's test pattern: every
    /// byte of the stream is one more than the previous one, modulo 256. A
    /// break in the pattern reveals samples lost anywhere before the reader.
    /// Stays in effect across restarts.
    ///
    /// # Errors
    ///
    /// [`SourceError::InvalidState`] while running, or a device error.
    pub fn set_test_mode(&mut self, on: bool) -> Result<(), SourceError> {
        let result = self.stopped_device()?.set_testmode(on);
        result.map_err(|e| self.failed(e))
    }

    fn stopped_device(&mut self) -> Result<&mut RtlSdr, SourceError> {
        match &mut self.state {
            State::Stopped(device) => Ok(device),
            State::Running(_) => Err(SourceError::InvalidState("the stream is running")),
            State::Lost(why) => Err(SourceError::DeviceLost(why.clone())),
        }
    }

    /// Classifies a device failure and remembers a loss.
    ///
    /// The error kind alone is not enough: on macOS, unplugging the receiver
    /// ends the stream with "not responding" (0xe00002ed), which the driver
    /// reports as an unknown error. So unless the kind is clear, the device
    /// is probed with a harmless request. If that fails as well, it is gone.
    fn failed(&mut self, error: RtlsdrError) -> SourceError {
        let disconnected = matches!(
            &error,
            RtlsdrError::Usb(e) if matches!(
                e.kind(),
                UsbErrorKind::Disconnected | UsbErrorKind::NotFound
            )
        );
        let unresponsive =
            || matches!(&self.state, State::Stopped(device) if device.reset_buffer().is_err());
        let why = error.to_string();
        if disconnected || unresponsive() {
            self.state = State::Lost(why.clone());
            SourceError::DeviceLost(why)
        } else {
            SourceError::Backend(why)
        }
    }

    /// Ends the stream, if any, and takes the device back.
    fn finish_stream(&mut self) -> Result<(), SourceError> {
        // Placeholder until the thread has returned the device.
        let interim = State::Lost("the streaming thread panicked".to_owned());
        let stream = match std::mem::replace(&mut self.state, interim) {
            State::Running(stream) => stream,
            other => {
                self.state = other;
                return Ok(());
            }
        };
        stream.cancel.cancel();
        match stream.worker.join() {
            Ok((device, result)) => {
                self.state = State::Stopped(device);
                result.map_err(|e| self.failed(e))
            }
            Err(_) => Err(SourceError::Backend(
                "the streaming thread panicked".to_owned(),
            )),
        }
    }
}

impl IqSource for RtlSdrSource {
    fn capabilities(&self) -> &SourceCapabilities {
        &self.capabilities
    }

    fn configure(&mut self, config: &StreamConfig) -> Result<AppliedConfig, SourceError> {
        self.stopped_device()?;
        self.capabilities.check(config)?;
        let gain = match config.gain {
            Some(GainSetting::Manual(gain)) => self
                .capabilities
                .gain
                .nearest_step(gain)
                .map_or(GainSetting::Automatic, GainSetting::Manual),
            Some(GainSetting::Automatic) | None => GainSetting::Automatic,
        };

        self.configured = false;
        let device = self.stopped_device()?;
        apply(device, config, gain).map_err(|e| self.failed(e))?;
        self.configured = true;
        Ok(AppliedConfig {
            center_frequency: config.center_frequency,
            sample_rate_hz: exact_sample_rate(config.sample_rate_hz),
            gain: Some(gain),
            correction_ppm: config.correction_ppm,
        })
    }

    fn start(&mut self) -> Result<(), SourceError> {
        let configured = self.configured;
        let device = self.stopped_device()?;
        if !configured {
            return Err(SourceError::InvalidState("the source is not configured"));
        }
        // Discards what the receiver buffered since the last stream.
        device.reset_buffer().map_err(|e| self.failed(e))?;

        let interim = State::Lost("the streaming thread could not be started".to_owned());
        let State::Stopped(device) = std::mem::replace(&mut self.state, interim) else {
            // Excluded by `stopped_device` above.
            return Err(SourceError::InvalidState("the stream is running"));
        };
        let (mut producer, samples) = queue(QUEUED_TRANSFERS, TRANSFER_BYTES);
        let cancel = CancelHandle::new();
        let thread_cancel = cancel.clone();
        let worker = thread::Builder::new()
            .name("rtlsdr-usb".to_owned())
            .spawn(move || {
                // The first transfer begins with samples from before the
                // start: 3248 bytes on the Blog V4, in spite of the reset
                // above. They are not contiguous with what follows.
                let mut stale = true;
                let result = device.read_async(
                    TRANSFERS_IN_FLIGHT,
                    TRANSFER_BYTES,
                    &thread_cancel,
                    |bytes| {
                        if !std::mem::take(&mut stale) {
                            producer.push(bytes);
                        }
                    },
                );
                (device, result)
            })
            .map_err(|e| SourceError::Backend(format!("cannot start a thread: {e}")))?;
        self.state = State::Running(Stream {
            worker,
            cancel,
            samples,
        });
        Ok(())
    }

    fn read(&mut self, buf: &mut [Sample], timeout: Duration) -> Result<ReadInfo, SourceError> {
        let stream = match &mut self.state {
            State::Running(stream) => stream,
            State::Stopped(_) => {
                return Err(SourceError::InvalidState("the stream is not running"));
            }
            State::Lost(why) => return Err(SourceError::DeviceLost(why.clone())),
        };
        match stream.samples.read(buf, timeout) {
            Ok(info) => Ok(info),
            Err(Empty::Timeout) => Err(SourceError::Timeout),
            // The thread ended by itself, so something has failed.
            Err(Empty::Closed) => Err(self.finish_stream().err().unwrap_or_else(|| {
                SourceError::Backend("the stream ended unexpectedly".to_owned())
            })),
        }
    }

    fn stop(&mut self) -> Result<(), SourceError> {
        self.finish_stream()
    }
}

impl Drop for RtlSdrSource {
    fn drop(&mut self) {
        // Nobody is left to report an error to. The driver powers the
        // receiver down when the device itself is dropped.
        let _ = self.stop();
    }
}

fn unavailable(error: RtlsdrError) -> SourceError {
    SourceError::Unavailable(error.to_string())
}

/// Applies a checked configuration. The order matters: the driver retunes as
/// part of setting the sample rate, which needs a valid frequency.
fn apply(device: &mut RtlSdr, config: &StreamConfig, gain: GainSetting) -> Result<(), RtlsdrError> {
    let frequency = u32::try_from(config.center_frequency.as_hz())
        .map_err(|_| RtlsdrError::RtlsdrErr("frequency out of range".to_owned()))?;
    device.set_center_freq(frequency)?;
    device.set_sample_rate(config.sample_rate_hz)?;
    device.set_freq_correction(config.correction_ppm)?;
    device.set_tuner_gain(match gain {
        GainSetting::Automatic => TunerGain::Auto,
        GainSetting::Manual(gain) => TunerGain::Manual(gain.as_tenths_db()),
    })
}

/// The tunable range (sources: `docs/development/hardware.md`). The Blog V4
/// models reach HF through a built-in upconverter.
fn tuning(model: BlogModel) -> TuningCapabilities {
    let lowest = match model {
        BlogModel::V4 | BlogModel::V4L => 500_000,
        BlogModel::None => 24_000_000,
    };
    let range = FrequencyRange::new(
        Frequency::from_hz(lowest),
        Frequency::from_hz(1_766_000_000),
    );
    TuningCapabilities::new(range.into_iter().collect())
}

/// The rate the RTL2832U resampler really produces for a requested rate. The
/// driver computes the same divider but reports the rate truncated to whole
/// hertz.
fn exact_sample_rate(requested_hz: u32) -> f64 {
    let scaled_crystal = u64::from(CRYSTAL_HZ) << 22;
    // The divider register has 28 bits, of which the lowest two are zero. Bit
    // 27 is also used as bit 28, which is what makes the low rates possible.
    let divider = (scaled_crystal / u64::from(requested_hz.max(1))) & 0x0FFF_FFFC;
    let effective = divider | ((divider & 0x0800_0000) << 1);
    // Both are below 2^53, so the conversions are exact.
    #[allow(clippy::cast_precision_loss)]
    let rate = scaled_crystal as f64 / effective as f64;
    rate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_rates_match_hand_computed_dividers() {
        // Vector set RTL-RATE-1 (docs/testing/validation.md). The scaled
        // crystal is 28.8e6 * 2^22 = 120 795 955 200 000.
        for (requested, divider) in [
            (2_400_000, 50_331_648.0),  // exact
            (1_000_000, 120_795_952.0), // 120 795 955 rounded down to 4n
            (3_200_000, 37_748_736.0),  // exact
            (250_000, 483_183_820.0),   // needs bit 28
        ] {
            let expected = 120_795_955_200_000.0 / divider;
            let actual = exact_sample_rate(requested);
            assert!((actual - expected).abs() < 1e-6, "{requested}: {actual}");
        }
    }

    #[test]
    fn every_selectable_rate_is_close_to_its_request() {
        // Truncation shrinks the divider by less than 4, which raises the
        // rate by less than rate * 4 / divider. The worst case is 3.2 MHz
        // with a divider of 37 748 736: 0.34 Hz.
        for range in [225_001..=300_000_u32, 900_001..=3_200_000] {
            for requested in range.step_by(997) {
                let error = exact_sample_rate(requested) - f64::from(requested);
                assert!((0.0..0.4).contains(&error), "{requested}: {error}");
            }
        }
    }

    #[test]
    fn gsm_900_is_tunable_and_dcs_1800_is_not() {
        for model in [BlogModel::V4, BlogModel::None] {
            let caps = tuning(model);
            let range = |lo, hi| {
                FrequencyRange::new(
                    Frequency::from_mhz(lo).unwrap(),
                    Frequency::from_mhz(hi).unwrap(),
                )
                .unwrap()
            };
            assert!(caps.covers(&range(925, 960)));
            assert!(caps.tunable_parts(&range(1805, 1880)).is_empty());
        }
    }
}
