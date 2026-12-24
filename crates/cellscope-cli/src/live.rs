//! The receivers this binary was built with.

use cellscope_sdr::{IqSource, SourceCapabilities};

/// An opened receiver.
pub(crate) struct Receiver {
    /// Manufacturer and product.
    pub(crate) name: String,
    pub(crate) source: Box<dyn IqSource>,
}

/// An attached receiver.
pub(crate) struct Device {
    pub(crate) index: usize,
    /// Manufacturer and product.
    pub(crate) name: String,
    pub(crate) serial: String,
    /// What it can do, or why it cannot be opened.
    pub(crate) capabilities: Result<SourceCapabilities, String>,
}

/// Lists the attached receivers. Opens each for a moment.
#[cfg(feature = "rtlsdr")]
pub(crate) fn devices() -> Result<Vec<Device>, String> {
    use cellscope_rtlsdr::RtlSdrSource;

    let devices = cellscope_rtlsdr::devices().map_err(|e| e.to_string())?;
    let devices = devices.into_iter().map(|device| Device {
        index: device.index,
        name: format!("{} {}", device.manufacturer, device.product),
        capabilities: RtlSdrSource::open(device.index)
            .map(|source| source.capabilities().clone())
            .map_err(|e| e.to_string()),
        serial: device.serial,
    });
    Ok(devices.collect())
}

/// Fails: there is no driver in this build.
#[cfg(not(feature = "rtlsdr"))]
pub(crate) fn devices() -> Result<Vec<Device>, String> {
    Err(NO_DRIVER.to_owned())
}

#[cfg(not(feature = "rtlsdr"))]
const NO_DRIVER: &str = "built without receiver support; build with `--features rtlsdr`";

/// Opens the receiver with this index.
#[cfg(feature = "rtlsdr")]
pub(crate) fn open(index: usize) -> Result<Receiver, String> {
    use cellscope_rtlsdr::{RtlSdrSource, devices};

    let devices = devices().map_err(|e| e.to_string())?;
    let Some(device) = devices.iter().find(|device| device.index == index) else {
        return Err(match devices.len() {
            0 => "no RTL-SDR receiver found".to_owned(),
            count => format!("no receiver {index}; found {count}"),
        });
    };
    let source = RtlSdrSource::open(index).map_err(|e| e.to_string())?;
    Ok(Receiver {
        name: format!("{} {}", device.manufacturer, device.product),
        source: Box::new(source),
    })
}

/// Fails: there is no driver in this build.
#[cfg(not(feature = "rtlsdr"))]
pub(crate) fn open(_index: usize) -> Result<Receiver, String> {
    Err(NO_DRIVER.to_owned())
}
