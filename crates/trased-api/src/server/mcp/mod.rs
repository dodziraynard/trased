//! Model Context Protocol endpoint: the same browser sessions as `/v1`, as
//! tools an agent can call.

mod apps;
mod handler;
pub mod oauth;
mod protocol;
pub mod tools;

pub use handler::{handle, not_a_stream};
