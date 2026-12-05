//! Integrity level to criticality: the map a node's derived scheduling
//! criticality is read through (phase 90 G5; named for severity until phase
//! 98, which took the standards' word: an ASIL, SIL or DAL is an integrity
//! level, and ISO 26262's severity is the S0-S3 class it is derived from).
//!
//! A hazard declares an `integrity` level on the scale of the profile its
//! contract `use:`s (`iso26262`, `iec61508`, ...). A node the hazard
//! reaches takes a criticality from it, on the closed set the scheduler
//! mappers rank by: `low`, `medium`, `high`. A profile states its map level
//! by level; [`criticality_of`] is the even split a scale without one
//! would take, and the split every reference profile whose levels allow it
//! states.
//!
//! The rule: rank 0 (the scale's first entry) is "no safety requirement" and
//! derives nothing; the remaining `n = len - 1` entries split evenly into
//! three buckets by `ceil(3 rank / n)`: 1 is `low`, 2 is `medium`, 3 is
//! `high`.
//!
//! No scale is the core grammar's (play_launch phase 107 A2): ISO 26262's
//! ASIL list and its map are the `iso26262` profile's, as IEC 61508's SIL
//! list is `iec61508`'s. A contract with hazards names its profile in
//! `use:` (a missing one is the consumer's error), so a default had
//! nothing left to do.

/// The criticality labels, ascending: the closed set of
/// `nodes.<n>.criticality` and of the scheduler mappers' rank.
pub const CRITICALITY_LEVELS: [&str; 3] = ["low", "medium", "high"];

/// The criticality an integrity level of `rank` on a scale of `scale_len` entries
/// derives, as one of [`CRITICALITY_LEVELS`]; `None` for rank 0 (no safety
/// requirement) and for a scale of fewer than two entries.
pub fn criticality_of(rank: usize, scale_len: usize) -> Option<&'static str> {
    let n = scale_len.saturating_sub(1);
    if rank == 0 || n == 0 {
        return None;
    }
    Some(match (rank * 3).div_ceil(n) {
        0 | 1 => CRITICALITY_LEVELS[0],
        2 => CRITICALITY_LEVELS[1],
        _ => CRITICALITY_LEVELS[2],
    })
}

/// The map over a whole scale: each level with the criticality it derives.
pub fn criticality_map<S: AsRef<str>>(scale: &[S]) -> Vec<(&str, Option<&'static str>)> {
    scale
        .iter()
        .enumerate()
        .map(|(rank, level)| (level.as_ref(), criticality_of(rank, scale.len())))
        .collect()
}

/// The Format Reference section that states the map.
pub fn render_markdown() -> String {
    let mut out = String::from("## Integrity level to criticality\n\n");
    out.push_str(
        "A node a hazard reaches (it feeds, detects for, reacts for, or commands for \
         the hazard) takes a scheduling criticality from the hazard's `integrity`, the MAX over \
         every hazard that reaches it. A written `criticality` on such a node is an error; on a \
         node no hazard reaches it stands.\n\n\
         The scale and the map are a profile's (phase 91 E6), named in `use:` (`use: { \
         iso26262: \"^1\" }`): the hazard's `integrity` is a level of the profile's \
         `integrity_scale`, and the profile's `criticality` map states, level by level, the \
         criticality each derives. The first entry of a scale is \"no safety requirement\" and \
         derives nothing. No scale is part of the core grammar. Reference profiles ship with \
         the checker: ",
    );
    let names: Vec<String> = crate::profile::reference()
        .iter()
        .map(|p| format!("`{}`", p.name))
        .collect();
    out.push_str(&names.join(", "));
    out.push_str(".\n\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_asil_list_splits_into_thirds() {
        let asil = ["QM", "ASIL_A", "ASIL_B", "ASIL_C", "ASIL_D"];
        assert_eq!(
            criticality_map(&asil),
            vec![
                ("QM", None),
                ("ASIL_A", Some("low")),
                ("ASIL_B", Some("medium")),
                ("ASIL_C", Some("high")),
                ("ASIL_D", Some("high")),
            ]
        );
    }

    #[test]
    fn other_scales_split_into_thirds() {
        // IEC 61508: none + SIL 1..4, the same shape as the ASIL list.
        let sil = ["none", "SIL_1", "SIL_2", "SIL_3", "SIL_4"];
        let got: Vec<_> = criticality_map(&sil).into_iter().map(|(_, c)| c).collect();
        assert_eq!(
            got,
            vec![
                None,
                Some("low"),
                Some("medium"),
                Some("high"),
                Some("high")
            ]
        );
        // Two levels: the one requirement is the top bucket.
        assert_eq!(criticality_of(1, 2), Some("high"));
        // One level, or rank 0: nothing.
        assert_eq!(criticality_of(0, 5), None);
        assert_eq!(criticality_of(1, 1), None);
    }
}
