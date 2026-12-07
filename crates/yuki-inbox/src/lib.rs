//! Webhook inbox: a loopback HTTP listener that records every request it gets
//! and answers a configurable reply, a user-chosen tunnel command that gives
//! its port a public URL, and a replay of a received request to another base.
//! The listener stops when its receiver is dropped, the tunnel with its handle.

mod listen;
mod replay;
mod reply;
mod tunnel;

pub use listen::{listen, Received};
pub use replay::{kept_header, replay};
pub use reply::Reply;
pub use tunnel::{
    installed, run as run_process, start as start_tunnel, Tunnel, TunnelEvent, DEFAULT_TUNNEL,
};
