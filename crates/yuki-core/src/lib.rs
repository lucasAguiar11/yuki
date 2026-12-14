pub mod auth;
pub mod bundle;
pub mod cookies;
pub mod error;
pub mod git;
pub mod net;
pub mod types;

pub use auth::{
    ApiKeyLocation, AuthConfig, InheritSource, OAuth1Location, OAuth1Signature, OAuth2ClientAuth,
    OAuth2Grant, OAuth2PkceMethod, Protocol,
};
pub use bundle::{VoleeoBundle, VoleeoWorkspace, VOLEEO_BUNDLE_VERSION};
pub use cookies::{CookieJar, SameSite, StoredCookie};
pub use error::{GrpcFailure, HttpFailure, SendFailure, YukiError};
pub use git::*;
pub use net::is_link_local_or_metadata;
pub use types::*;

/// `User-Agent` of a send whose request, folders and workspace set none.
pub const DEFAULT_USER_AGENT: &str = "Yuki";
