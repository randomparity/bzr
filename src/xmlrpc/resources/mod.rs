//! Bugzilla XML-RPC resource adapters built on top of the protocol client.

mod attachment;
mod bug;
mod bug_adjacency;
mod comment;
mod component;
mod group;
mod mappers;
mod server;
mod user;

pub(crate) use mappers::xmlrpc_id;
