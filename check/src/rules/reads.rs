//! Rules on which path reads a sampled input (since v0.3.50, design issue
//! 65): a path names the sampled subscriptions it reads without being
//! triggered by them in `reads:`, and a route from such an input lands on
//! those paths ([`NodeDecl::paths_reading`]).
//!
//! - `reads-unknown` (error): a `reads:` name that is not a `sampled: true`
//!   subscriber of the same node, nor (register K51, since v0.3.67) a
//!   server of it whose request triggers no path: such a request is
//!   latched, and the paths that read it act on it as on a sampled cache.
//!   A server whose request does trigger a path routes into that path and
//!   is not read.
//! - `reads-queue-shared` (error): a `buffer: queue` subscription read by
//!   two paths. A sampled read drains the whole queue, so the first reader
//!   takes everything and the second sees nothing.
//! - `sampled-triggering` (warning): a `sampled: true` subscription that is
//!   also a path's trigger input. That is real code (an rclcpp callback that
//!   stores the message runs once per message), and it is two facts: the
//!   triggered path is an ordinary triggering hop, released by the
//!   producer's arrivals, and the paths that read the cache are sampled hops
//!   that wait for their next release (RFC-0155 D3 as amended 2026-12-18).
//!   A warning so the author sees that `sampled: true` there does not break
//!   a route's feedback loop through the triggered path (the `causal-dag`
//!   rules still treat every sampled edge as breaking a cycle).
//! - `sampled-unread` (warning): a `sampled: true` subscription no path
//!   `reads:`, on a node with no timer path. Nothing reads it, so a route
//!   through it reaches no path.

use super::ValidationRule;
use crate::{CheckContext, graph::DataflowGraph};
use ros_launch_manifest_types::{Buffer, EffectiveTrigger, Manifest};

pub struct ReadsUnknownRule;

impl ValidationRule for ReadsUnknownRule {
    fn id(&self) -> &str {
        "reads-unknown"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (nname, node) in &manifest.nodes {
            for (pname, path) in &node.paths {
                for r in &path.reads {
                    let sampled = node
                        .subscribers
                        .get(r)
                        .is_some_and(|s| s.state == Some(true));
                    let handled = node.paths.values().any(|p| {
                        matches!(p.effective_trigger(), EffectiveTrigger::Input(ref ins) if ins.iter().any(|i| i == r))
                    });
                    if node.srv.contains_key(r) {
                        if handled {
                            ctx.error(
                                self.id(),
                                &format!("nodes.{nname}.paths.{pname}.reads"),
                                format!(
                                    "path '{pname}' of node '{nname}' reads '{r}', a server whose \
                                     request triggers a path of the node: that request routes \
                                     into the path it triggers, and only a request no path is \
                                     triggered by is latched and read"
                                ),
                            );
                        }
                        continue;
                    }
                    if !sampled {
                        let what = if node.subscribers.contains_key(r) {
                            "a subscriber of the node that is not `sampled: true`"
                        } else {
                            "no subscriber of the node"
                        };
                        ctx.error(
                            self.id(),
                            &format!("nodes.{nname}.paths.{pname}.reads"),
                            format!(
                                "path '{pname}' of node '{nname}' reads '{r}', which is {what}: \
                                 `reads:` names a sampled subscription of the same node, or a \
                                 server of it whose request triggers no path (a path released \
                                 by an input names it in `trigger: {{ input }}`)"
                            ),
                        );
                    }
                }
            }
        }
    }
}

/// Register K56 (v0.3.68): a selector read's `selects` names subscribers of
/// the same node, sampled or not, and never the entry itself.
pub struct ReadsSelectsUnknownRule;

impl ValidationRule for ReadsSelectsUnknownRule {
    fn id(&self) -> &str {
        "reads-selects-unknown"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (nname, node) in &manifest.nodes {
            for (pname, path) in &node.paths {
                for (entry, sel) in &path.selects {
                    for s in sel {
                        let why = if s == entry {
                            "the entry itself: a read cannot select among its own values"
                        } else if !node.subscribers.contains_key(s) {
                            "no subscriber of the node"
                        } else {
                            continue;
                        };
                        ctx.error(
                            self.id(),
                            &format!("nodes.{nname}.paths.{pname}.reads"),
                            format!(
                                "path '{pname}' of node '{nname}' reads '{entry}' as a selector of \
                                 '{s}', which is {why}. `selects` names subscribers of the same \
                                 node whose stored values the read chooses among"
                            ),
                        );
                    }
                }
            }
        }
    }
}

pub struct ReadsQueueSharedRule;

impl ValidationRule for ReadsQueueSharedRule {
    fn id(&self) -> &str {
        "reads-queue-shared"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (nname, node) in &manifest.nodes {
            for (sname, sub) in &node.subscribers {
                if sub.state != Some(true) || sub.buffer != Some(Buffer::Queue) {
                    continue;
                }
                let readers = node.paths_reading(sname);
                if readers.len() > 1 {
                    ctx.error(
                        self.id(),
                        &format!("nodes.{nname}.sub.{sname}.buffer"),
                        format!(
                            "subscription '{sname}' of node '{nname}' is a queue read by {} paths \
                             ({}): a read drains the queue, so the first reader takes every \
                             message and the others see none. Give it one reader, or make it \
                             `buffer: latest`",
                            readers.len(),
                            readers.join(", ")
                        ),
                    );
                }
            }
        }
    }
}

pub struct SampledTriggeringRule;

impl ValidationRule for SampledTriggeringRule {
    fn id(&self) -> &str {
        "sampled-triggering"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (nname, node) in &manifest.nodes {
            for (pname, path) in &node.paths {
                let EffectiveTrigger::Input(eps) = path.effective_trigger() else {
                    continue;
                };
                for ep in eps {
                    if node
                        .subscribers
                        .get(&ep)
                        .is_some_and(|s| s.state == Some(true))
                    {
                        ctx.warning(
                            self.id(),
                            &format!("nodes.{nname}.sub.{ep}.sampled"),
                            format!(
                                "subscription '{ep}' of node '{nname}' is `sampled: true` and \
                                 also triggers path '{pname}': '{pname}' is a triggered hop, \
                                 released by every message, and the paths that read the cache \
                                 are sampled hops that wait for their next release. \
                                 A route's loop through '{pname}' is not broken by `sampled`. If \
                                 '{pname}' only stores the message, this is the real code; if \
                                 it does not run per message, move the input to its `reads:`"
                            ),
                        );
                    }
                }
            }
        }
    }
}

pub struct SampledUnreadRule;

impl ValidationRule for SampledUnreadRule {
    fn id(&self) -> &str {
        "sampled-unread"
    }

    fn check(&self, manifest: &Manifest, _graph: &DataflowGraph, ctx: &mut CheckContext) {
        for (nname, node) in &manifest.nodes {
            // A node that declares no paths has not modelled its callbacks
            // yet; `explicit-trigger` covers that.
            if node.paths.is_empty() {
                continue;
            }
            for (sname, sub) in &node.subscribers {
                if sub.state != Some(true) || !node.paths_reading(sname).is_empty() {
                    continue;
                }
                ctx.warning(
                    self.id(),
                    &format!("nodes.{nname}.sub.{sname}"),
                    format!(
                        "subscription '{sname}' of node '{nname}' is `sampled: true`, but no path \
                         names it in `reads:` and the node has no timer path without a `reads:` \
                         of its own to read it: a route through it reaches no path. Name it in \
                         the reading path's `reads:`"
                    ),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ValidationRule;
    use crate::run_checks;
    use ros_launch_manifest_types::parse_manifest_str;

    fn run(yaml: &str, rule: &dyn ValidationRule) -> Vec<(String, String)> {
        let m = parse_manifest_str(yaml).expect("parses");
        run_checks(&m)
            .diagnostics
            .into_iter()
            .filter(|d| d.rule_id == rule.id())
            .map(|d| (d.rule_id, d.path))
            .collect()
    }

    const GATE: &str = "nodes:\n  gate:\n    sub:\n      cmd: {}\n      kin: { sampled: true }\n      \
                        BUF\n    pub:\n      out: {}\n      status: {}\n    paths:\n      \
                        fwd: { trigger: { input: [cmd] }, READS output: [out], max_latency: 1ms }\n      \
                        tick: { trigger: { timer: { rate: 10Hz } }, output: [status] }\n";

    fn gate(reads: &str, buf: &str) -> String {
        GATE.replace("READS", reads).replace("BUF", buf)
    }

    #[test]
    fn a_read_names_a_sampled_subscriber_of_its_node() {
        assert!(run(&gate("reads: [kin],", "q: {}"), &super::ReadsUnknownRule).is_empty());
        assert_eq!(
            run(&gate("reads: [cmd],", "q: {}"), &super::ReadsUnknownRule),
            [("reads-unknown".into(), "nodes.gate.paths.fwd.reads".into())]
        );
        assert_eq!(
            run(&gate("reads: [nope],", "q: {}"), &super::ReadsUnknownRule).len(),
            1
        );
    }

    /// Register K51: `reads:` may name a server of the node whose request
    /// triggers no path (a latched request), and not one whose request does.
    #[test]
    fn a_read_names_a_latched_request() {
        let op = |handler: &str, reads: &str| {
            format!(
                "nodes:\n  op:\n    srv:\n      operate: {{}}\n    pub:\n      cmd: {{}}\n    paths:\n{handler}      tick: {{ trigger: {{ timer: {{ rate: 30Hz }} }}, reads: {reads}, output: [cmd] }}\n"
            )
        };
        assert!(run(&op("", "[operate]"), &super::ReadsUnknownRule).is_empty());
        assert_eq!(
            run(
                &op(
                    "      serve: { trigger: { input: [operate] }, output: [cmd] }\n",
                    "[operate]"
                ),
                &super::ReadsUnknownRule
            ),
            [("reads-unknown".into(), "nodes.op.paths.tick.reads".into())]
        );
    }

    /// Register K56: a selector names subscribers of the node, sampled or
    /// not, never itself; the entry is still a read for `reads-unknown`.
    #[test]
    fn a_selector_names_subscribers_of_its_node() {
        let sel = |what: &str| {
            gate(
                &format!("reads: [{{ ep: kin, selects: [{what}] }}],"),
                "q: {}",
            )
        };
        assert!(run(&sel("cmd"), &super::ReadsSelectsUnknownRule).is_empty());
        assert!(run(&sel("cmd"), &super::ReadsUnknownRule).is_empty());
        assert_eq!(
            run(&sel("nope"), &super::ReadsSelectsUnknownRule),
            [(
                "reads-selects-unknown".into(),
                "nodes.gate.paths.fwd.reads".into()
            )]
        );
        assert_eq!(run(&sel("kin"), &super::ReadsSelectsUnknownRule).len(), 1);
        let m = parse_manifest_str(&sel("cmd")).unwrap();
        let fwd = &m.nodes["gate"].paths["fwd"];
        assert_eq!(fwd.reads, ["kin"]);
        assert_eq!(fwd.selects["kin"], ["cmd"]);
        // A map entry needs a non-empty `selects`.
        assert!(parse_manifest_str(&gate("reads: [{ ep: kin }],", "q: {}")).is_err());
    }

    #[test]
    fn a_queue_has_one_reader() {
        let two = "nodes:\n  n:\n    sub:\n      q: { sampled: true, buffer: queue }\n    pub:\n      \
                   o: {}\n    paths:\n      a: { trigger: { timer: { rate: 10Hz } }, reads: [q], \
                   output: [o] }\n      b: { trigger: { timer: { rate: 5Hz } }, reads: [q], \
                   output: [o] }\n";
        assert_eq!(
            run(two, &super::ReadsQueueSharedRule),
            [("reads-queue-shared".into(), "nodes.n.sub.q.buffer".into())]
        );
        // A latest cache may be read by any number of paths.
        assert!(
            run(
                &two.replace("queue", "latest"),
                &super::ReadsQueueSharedRule
            )
            .is_empty()
        );
        // Two timer paths and no `reads:`: both read it, by default.
        let default = two.replace(", reads: [q]", "");
        assert_eq!(run(&default, &super::ReadsQueueSharedRule).len(), 1);
    }

    /// rlm #46: `reads: []` on a timer path reads nothing; with the key
    /// absent the timer still reads an unnamed cache by default.
    #[test]
    fn an_empty_reads_reads_nothing() {
        let y = "nodes:\n  n:\n    sub:\n      a: { sampled: true }\n    pub:\n      o: {}\n    \
                 paths:\n      t: { trigger: { timer: { rate: 10Hz } }, READS output: [o] }\n";
        let m = |r: &str| parse_manifest_str(&y.replace("READS", r)).expect("parses");
        assert_eq!(m("").nodes["n"].paths_reading("a"), ["t"]);
        assert!(m("reads: [],").nodes["n"].paths_reading("a").is_empty());
        assert!(m("reads: [],").nodes["n"].paths["t"].reads_stated);
        assert!(!m("").nodes["n"].paths["t"].reads_stated);
        assert_eq!(
            run(&y.replace("READS", "reads: [],"), &super::SampledUnreadRule),
            [("sampled-unread".into(), "nodes.n.sub.a".into())]
        );
    }

    #[test]
    fn a_sampled_subscription_does_not_trigger() {
        let y = "nodes:\n  n:\n    sub:\n      a: { sampled: true }\n    pub:\n      o: {}\n    \
                 paths:\n      p: { trigger: { input: [a] }, output: [o] }\n";
        assert_eq!(
            run(y, &super::SampledTriggeringRule),
            [("sampled-triggering".into(), "nodes.n.sub.a.sampled".into())]
        );
        assert!(
            run(
                &y.replace("sampled: true", ""),
                &super::SampledTriggeringRule
            )
            .is_empty()
        );
    }

    #[test]
    fn a_sampled_subscription_is_read_by_something() {
        let y = "nodes:\n  n:\n    sub:\n      t: {}\n      a: { sampled: true }\n    pub:\n      \
                 o: {}\n    paths:\n      p: { trigger: { input: [t] }, READS output: [o] }\n";
        assert_eq!(
            run(&y.replace("READS", ""), &super::SampledUnreadRule),
            [("sampled-unread".into(), "nodes.n.sub.a".into())]
        );
        assert!(
            run(
                &y.replace("READS", "reads: [a],"),
                &super::SampledUnreadRule
            )
            .is_empty()
        );
        // A node with a timer path reads it there, as before v0.3.50.
        let timer = format!(
            "{}      k: {{ trigger: {{ timer: {{ rate: 1Hz }} }}, output: [o] }}\n",
            y.replace("READS ", "")
        );
        assert!(run(&timer, &super::SampledUnreadRule).is_empty());
    }
}
