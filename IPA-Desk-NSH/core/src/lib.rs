//! The work behind IPA Desk, without any interface: finding a version of an app,
//! downloading it, and installing it on one device after the user agreed.
//! Nothing here installs, buys or replaces anything by itself.
mod device;
mod failure;
mod job;
mod package;
mod process;
mod store;
mod version;

pub use device::{Approval, Change, Device, Installed, devices, prepare};
pub use failure::{Failure, Kind, Outcome};
pub use job::{Job, Stage};
pub use package::Package;
pub use store::{App, Catalog, Found, Release, account, destination, download, releases, search, sign_in_script};

#[cfg(test)]
mod simulation;
