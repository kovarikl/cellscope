//! The receivers this binary was built with.

use cellscope_sdr::IqSource;

/// An opened receiver.
pub(crate) struct Receiver {
    /// Manufacturer and product.
    pub(crate) name: String,
    pub(crate) source: Box<dyn IqSource>,
}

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
    Err("built without receiver support; build with `--features rtlsdr`".to_owned())
}
