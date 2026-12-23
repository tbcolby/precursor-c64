//! Counts what is stored, for `c64_core::room`.

use std::io::Result;

use c64_core::room::{dict_pages, left};

/// The size of the PDDB. The crate gives it away only in the small one for
/// emulators, where it takes the place of the usual size here.
fn pddb_size() -> usize {
    #[allow(unused_imports)]
    use pddb::*;
    PDDB_A_LEN
}
#[allow(dead_code)]
const PDDB_A_LEN: usize = 98 << 20;

fn pages_of(pddb: &pddb::Pddb, dict: &str) -> Result<usize> {
    let keys = pddb.list_keys(dict, None)?;
    // A key that is gone in the meantime takes nothing.
    let size = |k: &String| Some(pddb.get(dict, k, None, false, false, None, None::<fn()>).ok()?.attributes().ok()?.reserved);
    Ok(dict_pages(keys.iter().filter_map(size)))
}

/// Pages this app may still use. None if they can't be counted.
pub fn pages_left(own: &[&str]) -> Option<usize> {
    let pddb = pddb::Pddb::new();
    let (mut mine, mut all) = (0, 0);
    for dict in pddb.list_dict(None).ok()? {
        let n = pages_of(&pddb, &dict).unwrap_or(0);
        all += n;
        if own.contains(&dict.as_str()) {
            mine += n;
        }
    }
    let left = left(pddb_size(), mine, all);
    log::info!("storage: {mine} pages are ours, {all} everybody's, {left} left for us");
    Some(left)
}
