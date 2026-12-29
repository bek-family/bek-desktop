//! Where the computer is, as GeoClue finds it: asked once, by an app the
//! person let know it.

use std::time::{Duration, Instant};

use zbus::blocking::Connection;
use zbus::zvariant::OwnedObjectPath;

use crate::{Result, ServiceError};

/// How long it is looked for.
const PATIENCE: Duration = Duration::from_secs(30);
const LOOKS: Duration = Duration::from_millis(500);
/// GeoClue's word for as near as it can: a street's number.
const EXACT: u32 = 8;

#[zbus::proxy(
    interface = "org.freedesktop.GeoClue2.Manager",
    default_service = "org.freedesktop.GeoClue2",
    default_path = "/org/freedesktop/GeoClue2/Manager",
    gen_async = false,
    blocking_name = "ManagerProxy"
)]
trait Manager {
    fn get_client(&self) -> zbus::Result<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "org.freedesktop.GeoClue2.Client",
    default_service = "org.freedesktop.GeoClue2",
    gen_async = false,
    blocking_name = "ClientProxy"
)]
trait Client {
    fn start(&self) -> zbus::Result<()>;
    fn stop(&self) -> zbus::Result<()>;
    #[zbus(property)]
    fn set_desktop_id(&self, id: &str) -> zbus::Result<()>;
    #[zbus(property)]
    fn set_requested_accuracy_level(&self, level: u32) -> zbus::Result<()>;
    #[zbus(property)]
    fn location(&self) -> zbus::Result<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "org.freedesktop.GeoClue2.Location",
    default_service = "org.freedesktop.GeoClue2",
    gen_async = false,
    blocking_name = "LocationProxy"
)]
trait Location {
    #[zbus(property)]
    fn latitude(&self) -> zbus::Result<f64>;
    #[zbus(property)]
    fn longitude(&self) -> zbus::Result<f64>;
}

/// Degrees north and east, for the app whose `.desktop` file is `app`. For a
/// thread of its own.
///
/// # Errors
///
/// When there is no GeoClue, or it did not find it.
pub fn find(app: &str) -> Result<(f64, f64)> {
    let system = Connection::system()?;
    let path = ManagerProxy::new(&system)?.get_client()?;
    let client = ClientProxy::builder(&system)
        .path(path)?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()?;
    client.set_desktop_id(app)?;
    client.set_requested_accuracy_level(EXACT)?;
    client.start()?;
    let until = Instant::now() + PATIENCE;
    while Instant::now() < until {
        let place = client.location()?;
        if place.as_str() != "/" {
            let place = LocationProxy::builder(&system).path(place)?.build()?;
            let found = (place.latitude()?, place.longitude()?);
            client.stop()?;
            return Ok(found);
        }
        std::thread::sleep(LOOKS);
    }
    client.stop()?;
    Err(ServiceError::Answer("the place was not found".to_owned()))
}
