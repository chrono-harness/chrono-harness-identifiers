//! Compiled by rustc for the launcher and by the registered Verus test root.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(not(verus_keep_ghost), derive(Clone, Copy, Debug, PartialEq, Eq))]
pub enum Scratch {
    Managed,
    Supervise,
    Linked,
    Temporary,
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    (r == Scratch::Managed) == managed,
    (r == Scratch::Supervise) == (!managed && !actions && main && safe),
    (r == Scratch::Linked) == (!managed && (actions || !main || !safe) && linked),
    (r == Scratch::Temporary) == (!managed && (actions || !main || !safe) && !linked),
))]
pub fn scratch(managed: bool, actions: bool, main: bool, safe: bool, linked: bool) -> Scratch {
    if managed {
        Scratch::Managed
    } else if !actions && main && safe {
        Scratch::Supervise
    } else if linked {
        Scratch::Linked
    } else {
        Scratch::Temporary
    }
}

#[cfg_attr(not(verus_keep_ghost), derive(Clone, Copy, Debug, PartialEq, Eq))]
pub enum Step {
    Format,
    FormatTests,
    Build,
    Test,
    Prove,
    ProveTests,
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r[0] == Step::Format, r[1] == Step::FormatTests,
    r[2] == Step::Build, r[3] == Step::Test,
    r[4] == Step::Prove, r[5] == Step::ProveTests,
))]
pub fn steps() -> [Step; 6] {
    use Step::*;
    [Format, FormatTests, Build, Test, Prove, ProveTests]
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (linked && dep_info && (forall |i: int| 0 <= i < 8 ==> fields[i])),
))]
pub fn accepted(fields: [bool; 8], linked: bool, dep_info: bool) -> bool {
    fields[0]
        && fields[1]
        && fields[2]
        && fields[3]
        && fields[4]
        && fields[5]
        && fields[6]
        && fields[7]
        && linked
        && dep_info
}

// jq -c emits one JSON value per line, with newlines inside strings escaped.
// With several input documents jq -e selects the last document's result.
#[cfg(not(verus_keep_ghost))]
pub fn read_fields(output: &[u8]) -> Option<[bool; 8]> {
    let mut lines = std::str::from_utf8(output).ok()?.lines().rev();
    let verified = lines.next()?;
    let errors = lines.next()?;
    let vir_error = lines.next()?;
    let error = lines.next()?;
    let entire = lines.next()?;
    let success = lines.next()?;
    let commit = lines.next()?;
    let version = lines.next()?;
    // In jq's ordering, strings, arrays and objects sort after numbers.
    let positive =
        verified.starts_with(['"', '[', '{']) || verified.parse::<f64>().is_ok_and(|n| n > 0.0);
    Some([
        version == r#""0.2026.12.06.d8ac11a""#,
        commit == r#""d8ac11accc6e2977d3f2b528d81cca437b47f18f""#,
        success == "true",
        entire == "true",
        error == "false",
        vir_error == "false",
        errors.parse::<f64>() == Ok(0.0),
        positive,
    ])
}
