//! How much may still be stored.
//!
//! The Precursor's storage can't be asked how full it is. It takes pages from a
//! pool of at most 1019, set up with about half of the free ones, give or take a
//! tenth. When the pool runs out, it stops everything and asks for the names of
//! hidden bases. So this counts what is stored, and says no before that.

pub const PAGE: usize = 4096;
/// Bytes of a file in one page.
const HOLDS: usize = 4000;
/// Pages that an import leaves free, for saved places and best scores.
pub const KEEP: usize = 40;

/// The smallest pool that storage of this many bytes can have been set up with.
pub fn pool(area: usize) -> usize { (area / PAGE * 2 / 5).min(1019) }

/// Pages one more file takes.
pub fn pages(len: usize) -> usize { len.div_ceil(HOLDS) + 1 }

/// Pages of a dictionary with files of these sizes: small ones share pages.
pub fn dict_pages(sizes: impl IntoIterator<Item = usize>) -> usize {
    let (mut large, mut small, mut files) = (0, 0usize, 0usize);
    for s in sizes {
        files += 1;
        if s < HOLDS {
            small += s.max(64);
        } else {
            large += s.div_ceil(HOLDS);
        }
    }
    2 + large + (small * 3 / 2).div_ceil(HOLDS) + files / 24
}

/// Pages this app may still use, when it uses `mine` and everybody `all`.
pub fn left(area: usize, mine: usize, all: usize) -> usize {
    let pool = pool(area);
    let own = (pool * 3 / 4).saturating_sub(mine);
    // With more stored than the largest pool holds, there has been a new one
    // since. How much is left in that can't be known.
    let largest = (area / PAGE * 3 / 5).min(1019);
    if all < largest { own.min((pool - pool / 8).saturating_sub(all)) } else { own }
}

/// Why an import doesn't fit, for the screen.
pub fn full(name: &str, len: usize, left: usize) -> String {
    let kb = |pages: usize| pages * PAGE / 1024;
    format!(
        "There isn't enough storage left for {name}: it needs {} KB, and {} KB can be used. Delete a program first.",
        kb(pages(len)),
        kb(left.saturating_sub(KEEP))
    )
}

/// Does an import of this size fit, with something left for saving?
pub fn fits(len: usize, left: usize) -> bool { pages(len).saturating_add(KEEP) <= left }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_small_storage_takes_some_disks_and_then_says_no() {
        let area = 4 << 20;
        assert_eq!(pool(area), 409);
        let (mut mine, mut disks) = (4, 0);
        while fits(174_848, left(area, mine, mine + 40)) {
            mine += pages(174_848);
            disks += 1;
        }
        assert!((3..=6).contains(&disks), "{disks}");
        assert!(mine + 40 + KEEP < pool(area));
        assert!(full("a.d64", 174_848, left(area, mine, mine + 40)).contains("needs 180 KB"));
    }

    #[test]
    fn others_count_until_there_must_have_been_a_new_pool() {
        let area = 98 << 20;
        assert_eq!(pool(area), 1019);
        assert_eq!(left(area, 0, 0), 764);
        assert_eq!(left(area, 0, 800), 92);
        assert_eq!(left(area, 0, 1000), 0);
        assert_eq!((left(4 << 20, 0, 420), left(4 << 20, 0, 610)), (0, 0));
        assert_eq!(left(area, 10, 5000), 754);
        assert_eq!(left(area, 900, 5000), 0);
    }

    #[test]
    fn small_files_share_pages() {
        assert_eq!(dict_pages([]), 2);
        assert_eq!(dict_pages([2; 20]), 3);
        assert_eq!(dict_pages([174_848]), 2 + 44);
    }
}
