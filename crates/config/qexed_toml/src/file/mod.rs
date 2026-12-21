#[cfg(feature = "secrets")]
mod secret;
#[cfg(feature = "secrets")]
pub use secret::{create_file, has_file, load_file, save_file};
#[cfg(not(feature = "secrets"))]
mod no_secret;
#[cfg(not(feature = "secrets"))]
pub use no_secret::{create_file, has_file, load_file, save_file};
