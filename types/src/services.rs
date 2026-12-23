//! The hops a service call adds to a route (register K51, after v0.3.66;
//! autoware-contract #144). One definition, called by derive's route
//! search and by a consumer's own searches (play_launch's nominal search
//! and reaction walk), so every route search sees the same service hops.
//!
//! - **Request.** A client endpoint named in a path's `output` reaches the
//!   server. Where the request triggers a path of the server (its
//!   `trigger: { input }` names the server endpoint), the hop lands on that
//!   handler path, a triggering hop. Where it triggers none, the request is
//!   **latched**: the server node keeps it, and the paths that read it act on
//!   it, exactly as for a sampled subscription ([`crate::paths_reading`]: the
//!   paths whose `reads:` names the server endpoint, else the node's timer
//!   paths that state no `reads:`). Each such read is a polled hop, charged
//!   as a sampled read is (the reader's period; release jitter as for a
//!   sampled read). No handler and no reader: no hop, never a guessed one.
//! - **Response.** Back to the client only when one of the client node's
//!   paths names the client endpoint as its trigger (a callback that waits on
//!   the result), and only from a handler path. A call whose result no path
//!   waits on adds no return hop, and a latched request has no handler to
//!   answer from.

/// The path-level hops of one client-server pair.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServiceHops {
    /// (client path, server path, the hop is a latched request's read).
    pub request: Vec<(String, String, bool)>,
    /// (server handler path, client path triggered by the response).
    pub response: Vec<(String, String)>,
}

/// The hops of one client endpoint calling one server endpoint, from the
/// path facts of the two nodes.
///
/// - `callers`: the client node's paths whose `output` names the client
///   endpoint.
/// - `on_response`: the client node's paths whose trigger names the client
///   endpoint.
/// - `handlers`: the server node's paths whose trigger names the server
///   endpoint.
/// - `readers`: the server node's paths that read the server endpoint,
///   [`crate::paths_reading`] over it. Used only when `handlers` is empty.
pub fn service_hops(
    callers: &[&str],
    on_response: &[&str],
    handlers: &[&str],
    readers: &[&str],
) -> ServiceHops {
    let mut hops = ServiceHops::default();
    let (targets, latched): (&[&str], bool) = if handlers.is_empty() {
        (readers, true)
    } else {
        (handlers, false)
    };
    for c in callers {
        for t in targets {
            hops.request.push((c.to_string(), t.to_string(), latched));
        }
    }
    if !latched {
        for h in handlers {
            for r in on_response {
                hops.response.push((h.to_string(), r.to_string()));
            }
        }
    }
    hops
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_lands_on_its_handler_and_answers_a_waiting_callback() {
        let h = service_hops(&["call"], &["done"], &["serve"], &["tick"]);
        assert_eq!(h.request, vec![("call".into(), "serve".into(), false)]);
        assert_eq!(h.response, vec![("serve".into(), "done".into())]);
    }

    #[test]
    fn a_latched_request_is_read_and_answers_nothing() {
        let h = service_hops(&["call"], &["done"], &[], &["tick"]);
        assert_eq!(h.request, vec![("call".into(), "tick".into(), true)]);
        assert!(h.response.is_empty());
    }

    #[test]
    fn no_caller_handler_or_reader_is_no_hop() {
        assert_eq!(
            service_hops(&[], &[], &["serve"], &[]),
            ServiceHops::default()
        );
        assert_eq!(
            service_hops(&["call"], &[], &[], &[]),
            ServiceHops::default()
        );
        // A result no path waits on: the request only.
        let h = service_hops(&["call"], &[], &["serve"], &[]);
        assert_eq!(h.request.len(), 1);
        assert!(h.response.is_empty());
    }
}
