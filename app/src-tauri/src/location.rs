//! Localização do aparelho. No Windows usa a API nativa (Windows.Devices.Geolocation);
//! nas outras plataformas devolve `unsupported` e a interface cai na do navegador.

use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct DevicePosition {
    pub lat: f64,
    pub lng: f64,
    /// Raio de incerteza, em metros.
    pub accuracy: f64,
}

/// `denied` (permissão), `unsupported` (sem API nativa) ou `failed`.
#[derive(Debug, Serialize)]
pub struct LocationError {
    pub kind: &'static str,
    pub message: String,
}

#[cfg(windows)]
fn read_position() -> Result<DevicePosition, LocationError> {
    use windows::Devices::Geolocation::{Geolocator, PositionAccuracy};
    use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

    // Ignora o erro: se a thread já estava iniciada, segue.
    let _ = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };

    let fail = |e: windows::core::Error| LocationError {
        // E_ACCESSDENIED = 0x80070005
        kind: if e.code().0 as u32 == 0x8007_0005 {
            "denied"
        } else {
            "failed"
        },
        message: format!("{} (0x{:08X})", e.message(), e.code().0 as u32),
    };

    let locator = Geolocator::new().map_err(fail)?;
    locator.SetDesiredAccuracy(PositionAccuracy::High).map_err(fail)?;
    let position = locator
        .GetGeopositionAsync()
        .map_err(fail)?
        .join()
        .map_err(fail)?;
    let coordinate = position.Coordinate().map_err(fail)?;
    let point = coordinate.Point().map_err(fail)?.Position().map_err(fail)?;
    let accuracy = coordinate.Accuracy().unwrap_or(50.0);
    Ok(DevicePosition {
        lat: point.Latitude,
        lng: point.Longitude,
        accuracy,
    })
}

#[cfg(not(windows))]
fn read_position() -> Result<DevicePosition, LocationError> {
    Err(LocationError {
        kind: "unsupported",
        message: "sem API nativa nesta plataforma".into(),
    })
}

/// Posição atual do aparelho.
#[tauri::command]
pub async fn device_location() -> Result<DevicePosition, LocationError> {
    tauri::async_runtime::spawn_blocking(read_position)
        .await
        .map_err(|e| LocationError {
            kind: "failed",
            message: e.to_string(),
        })?
}
