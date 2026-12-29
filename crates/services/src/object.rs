//! An object of another service on the bus, asked for what it says and does
//! by name: most services here are asked for a few things each.

use serde::Serialize;
use zbus::blocking::{Connection, Proxy};
use zbus::proxy::CacheProperties;
use zbus::zvariant::{DynamicType, OwnedValue, Value};

use crate::Result;

/// An object's interface, on its service.
#[derive(Clone, Debug)]
pub struct Object {
    pub proxy: Proxy<'static>,
}

impl Object {
    /// # Errors
    ///
    /// When a name is none.
    pub fn new(bus: &Connection, service: &str, path: &str, interface: &str) -> Result<Self> {
        let proxy = zbus::blocking::proxy::Builder::new(bus)
            .destination(service.to_owned())?
            .path(path.to_owned())?
            .interface(interface.to_owned())?
            .cache_properties(CacheProperties::No)
            .build()?;
        Ok(Self { proxy })
    }

    /// The same object by another interface of its.
    ///
    /// # Errors
    ///
    /// When the name is none.
    pub fn by(&self, interface: &str) -> Result<Self> {
        let (service, path) = (self.proxy.destination().as_str(), self.proxy.path().as_str());
        Self::new(self.proxy.connection(), service, path, interface)
    }

    /// What it says of itself by `name`; none, when it says nothing so.
    #[must_use]
    pub fn get<T>(&self, name: &str) -> Option<T>
    where
        T: TryFrom<OwnedValue>,
        T::Error: Into<zbus::Error>,
    {
        self.proxy.get_property(name).ok()
    }

    /// # Errors
    ///
    /// When it does not let it be set.
    pub fn set<'v>(&self, name: &str, value: impl Into<Value<'v>>) -> Result<()> {
        Ok(self.proxy.set_property(name, value.into())?)
    }

    /// # Errors
    ///
    /// When it does not do it.
    pub fn call(&self, method: &str, arguments: &(impl Serialize + DynamicType)) -> Result<()> {
        self.proxy.call_method(method, arguments)?;
        Ok(())
    }

    /// # Errors
    ///
    /// When it does not do it, or answers something else.
    pub fn ask<T>(&self, method: &str, arguments: &(impl Serialize + DynamicType)) -> Result<T>
    where
        T: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
    {
        Ok(self.proxy.call(method, arguments)?)
    }
}
